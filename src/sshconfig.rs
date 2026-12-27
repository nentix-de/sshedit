//! Lossless parser and serializer for ssh_config files.
//!
//! Every line is stored with its original text and line ending (`\n`, `\r\n` or none).
//! Loading and saving without changes therefore yields a byte-identical file.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub eol: String,
}

impl Line {
    pub fn new(text: impl Into<String>, eol: &str) -> Self {
        Line {
            text: text.into(),
            eol: eol.to_string(),
        }
    }
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
    pub fn is_comment(&self) -> bool {
        self.text.trim_start().starts_with('#')
    }
    pub fn directive(&self) -> Option<Directive> {
        Directive::parse(&self.text)
    }
}

/// An option line split into its parts, so that everything survives an edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Directive {
    pub indent: String,
    pub key: String,
    pub sep: String,
    pub value: String,
    pub trailing: String,
}

impl Directive {
    pub fn parse(text: &str) -> Option<Directive> {
        let t = text.trim_start();
        if t.is_empty() || t.starts_with('#') {
            return None;
        }
        let indent = text[..text.len() - t.len()].to_string();
        let key_end = t.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(t.len());
        let key = t[..key_end].to_string();
        let after = &t[key_end..];
        // separator: whitespace, optionally one '=', whitespace again
        let mut sep_len = after.len() - after.trim_start().len();
        let rest = &after[sep_len..];
        if let Some(r) = rest.strip_prefix('=') {
            sep_len += 1;
            sep_len += r.len() - r.trim_start().len();
        }
        let sep = after[..sep_len].to_string();
        let v = &after[sep_len..];
        let value = v.trim_end().to_string();
        let trailing = v[value.len()..].to_string();
        Some(Directive {
            indent,
            key,
            sep,
            value,
            trailing,
        })
    }

    pub fn render(&self) -> String {
        format!("{}{}{}{}{}", self.indent, self.key, self.sep, self.value, self.trailing)
    }

    pub fn key_lower(&self) -> String {
        self.key.to_ascii_lowercase()
    }

    /// Value without surrounding quotes.
    pub fn value_unquoted(&self) -> String {
        unquote(&self.value)
    }

    /// Value as an argument list (respecting quotes).
    pub fn args(&self) -> Vec<String> {
        split_args(&self.value)
    }
}

pub fn unquote(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        v[1..v.len() - 1].to_string()
    } else {
        v.to_string()
    }
}

pub fn split_args(v: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut has = false;
    for c in v.chars() {
        match c {
            '"' => {
                in_q = !in_q;
                has = true;
            }
            c if c.is_whitespace() && !in_q => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    out
}

/// Splits text into lines, keeping the original line endings.
pub fn split_lines(text: &str) -> Vec<Line> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(pos) = rest.find('\n') {
        let (line, eol) = if pos > 0 && rest.as_bytes()[pos - 1] == b'\r' {
            (&rest[..pos - 1], "\r\n")
        } else {
            (&rest[..pos], "\n")
        };
        out.push(Line::new(line, eol));
        rest = &rest[pos + 1..];
    }
    if !rest.is_empty() {
        out.push(Line::new(rest, ""));
    }
    out
}

pub fn join_lines(lines: &[Line]) -> String {
    let mut s = String::new();
    for l in lines {
        s.push_str(&l.text);
        s.push_str(&l.eol);
    }
    s
}

#[derive(Clone, Debug, PartialEq, Eq, Copy)]
pub enum BlockKind {
    Host,
    Match,
}

/// A `Host` or `Match` block with its notes (comments right above it) and body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub notes: Vec<Line>,
    pub header: Line,
    pub body: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigFile {
    pub preamble: Vec<Line>,
    pub blocks: Vec<Block>,
    pub eol: String,
}

fn is_block_start(l: &Line) -> bool {
    l.directive()
        .map(|d| {
            let k = d.key_lower();
            k == "host" || k == "match"
        })
        .unwrap_or(false)
}

impl ConfigFile {
    pub fn parse(text: &str) -> ConfigFile {
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" }.to_string();
        let mut preamble: Vec<Line> = Vec::new();
        let mut blocks: Vec<Block> = Vec::new();
        let mut pending: Vec<Line> = Vec::new();
        for line in split_lines(text) {
            if is_block_start(&line) {
                let mut split = pending.len();
                while split > 0 && pending[split - 1].is_comment() {
                    split -= 1;
                }
                let notes = pending.split_off(split);
                let target = match blocks.last_mut() {
                    Some(b) => &mut b.body,
                    None => &mut preamble,
                };
                target.append(&mut pending);
                blocks.push(Block {
                    notes,
                    header: line,
                    body: Vec::new(),
                });
            } else if line.is_blank() || line.is_comment() {
                pending.push(line);
            } else {
                let target = match blocks.last_mut() {
                    Some(b) => &mut b.body,
                    None => &mut preamble,
                };
                target.append(&mut pending);
                target.push(line);
            }
        }
        let target = match blocks.last_mut() {
            Some(b) => &mut b.body,
            None => &mut preamble,
        };
        target.append(&mut pending);
        ConfigFile { preamble, blocks, eol }
    }

    pub fn serialize(&self) -> String {
        let mut s = join_lines(&self.preamble);
        for b in &self.blocks {
            s.push_str(&join_lines(&b.notes));
            s.push_str(&b.header.text);
            s.push_str(&b.header.eol);
            s.push_str(&join_lines(&b.body));
        }
        s
    }

    /// All option lines outside of blocks (e.g. `Include`).
    pub fn preamble_directives(&self) -> Vec<Directive> {
        self.preamble.iter().filter_map(|l| l.directive()).collect()
    }

    /// All lines in file order (for finding includes).
    pub fn all_directives(&self) -> Vec<Directive> {
        let mut v = self.preamble_directives();
        for b in &self.blocks {
            v.extend(b.body.iter().filter_map(|l| l.directive()));
        }
        v
    }

    /// Line number (1-based) of a block's header line.
    pub fn header_line_no(&self, idx: usize) -> usize {
        let mut n = self.preamble.len();
        for (i, b) in self.blocks.iter().enumerate() {
            n += b.notes.len();
            if i == idx {
                return n + 1;
            }
            n += 1 + b.body.len();
        }
        n
    }

    /// Makes sure everything before the end is terminated by a line ending and
    /// blocks are separated by a blank line (only called after structural changes).
    fn normalize_structure(&mut self) {
        let eol = self.eol.clone();
        if let Some(last) = self.preamble.last_mut() {
            if last.eol.is_empty() {
                last.eol = eol.clone();
            }
        }
        if !self.blocks.is_empty() && !self.preamble.is_empty() {
            let ends_blank = self.preamble.last().is_some_and(|l| l.is_blank());
            if !ends_blank {
                self.preamble.push(Line::new("", &eol));
            }
        }
        let n = self.blocks.len();
        for (i, b) in self.blocks.iter_mut().enumerate() {
            let last = b.body.last_mut().unwrap_or(&mut b.header);
            if last.eol.is_empty() {
                last.eol = eol.clone();
            }
            if i + 1 < n {
                let ends_blank = b.body.last().is_some_and(|l| l.is_blank());
                if !ends_blank {
                    b.body.push(Line::new("", &eol));
                }
            }
        }
    }

    pub fn add_block(&mut self, name: &str, lines: &[(&str, &str)]) -> usize {
        let eol = self.eol.clone();
        let mut b = Block {
            notes: Vec::new(),
            header: Line::new(format!("Host {name}"), &eol),
            body: Vec::new(),
        };
        for (k, v) in lines {
            b.body.push(Line::new(format!("    {k} {v}"), &eol));
        }
        self.blocks.push(b);
        self.normalize_structure();
        self.blocks.len() - 1
    }

    pub fn duplicate_block(&mut self, idx: usize, new_name: &str) -> usize {
        let mut b = self.blocks[idx].clone();
        b.set_patterns(new_name);
        // do not duplicate trailing separator lines
        while b.body.last().is_some_and(|l| l.is_blank()) {
            b.body.pop();
        }
        self.blocks.insert(idx + 1, b);
        self.normalize_structure();
        idx + 1
    }

    pub fn remove_block(&mut self, idx: usize) {
        self.blocks.remove(idx);
        if let Some(last) = self.blocks.last_mut() {
            // The file still ends with a line ending if it did before; nothing else to do.
            let _ = last;
        }
    }

    /// Inserts a block at position `idx` (e.g. when moving between files).
    pub fn insert_block(&mut self, idx: usize, mut b: Block) -> usize {
        while b.body.last().is_some_and(|l| l.is_blank()) {
            b.body.pop();
        }
        // adapt line endings to the target file
        let eol = self.eol.clone();
        for l in b
            .notes
            .iter_mut()
            .chain(std::iter::once(&mut b.header))
            .chain(b.body.iter_mut())
        {
            if !l.eol.is_empty() {
                l.eol = eol.clone();
            }
        }
        let idx = idx.min(self.blocks.len());
        self.blocks.insert(idx, b);
        self.normalize_structure();
        idx
    }

    /// Moves block `from` to position `to` (index after removal).
    pub fn move_block(&mut self, from: usize, to: usize) {
        if from == to || from >= self.blocks.len() {
            return;
        }
        // Trailing separator lines stay with their block; normalization takes care of spacing.
        let b = self.blocks.remove(from);
        let to = to.min(self.blocks.len());
        self.blocks.insert(to, b);
        self.normalize_structure();
    }
}

impl Block {
    pub fn kind(&self) -> BlockKind {
        match self.header.directive().map(|d| d.key_lower()).as_deref() {
            Some("match") => BlockKind::Match,
            _ => BlockKind::Host,
        }
    }

    /// Pattern text of the header line, e.g. `web` or `old-*`.
    pub fn patterns(&self) -> String {
        self.header.directive().map(|d| d.value).unwrap_or_default()
    }

    pub fn pattern_list(&self) -> Vec<String> {
        self.header.directive().map(|d| d.args()).unwrap_or_default()
    }

    pub fn display_name(&self) -> String {
        match self.kind() {
            BlockKind::Host => self.patterns(),
            BlockKind::Match => format!("Match {}", self.patterns()),
        }
    }

    /// Wildcard block (`Host *`, `old-*`, negation) or `Match`.
    pub fn is_pattern(&self) -> bool {
        self.kind() == BlockKind::Match
            || self
                .pattern_list()
                .iter()
                .any(|p| p.contains('*') || p.contains('?') || p.starts_with('!'))
    }

    pub fn set_patterns(&mut self, new: &str) {
        if let Some(mut d) = self.header.directive() {
            d.value = new.trim().to_string();
            self.header.text = d.render();
        }
    }

    fn eol(&self) -> String {
        if !self.header.eol.is_empty() {
            return self.header.eol.clone();
        }
        self.body
            .iter()
            .find(|l| !l.eol.is_empty())
            .map(|l| l.eol.clone())
            .unwrap_or_else(|| "\n".to_string())
    }

    /// (index in body, directive) of all option lines.
    pub fn directives(&self) -> Vec<(usize, Directive)> {
        self.body
            .iter()
            .enumerate()
            .filter_map(|(i, l)| l.directive().map(|d| (i, d)))
            .collect()
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.find(key).map(|(_, d)| d.value_unquoted())
    }

    pub fn find(&self, key: &str) -> Option<(usize, Directive)> {
        let k = key.to_ascii_lowercase();
        self.directives().into_iter().find(|(_, d)| d.key_lower() == k)
    }

    pub fn get_all(&self, key: &str) -> Vec<(usize, Directive)> {
        let k = key.to_ascii_lowercase();
        self.directives()
            .into_iter()
            .filter(|(_, d)| d.key_lower() == k)
            .collect()
    }

    fn default_indent(&self) -> String {
        self.directives()
            .first()
            .map(|(_, d)| d.indent.clone())
            .unwrap_or_else(|| "    ".to_string())
    }

    /// Sets the value of the first line with `key` (keeping the spelling of the keyword) or
    /// appends a new line. An empty value removes the line.
    pub fn set(&mut self, key: &str, value: &str) {
        match self.find(key) {
            Some((i, _)) if value.trim().is_empty() => self.remove_line(i),
            Some((i, mut d)) => {
                d.value = value.trim().to_string();
                self.body[i].text = d.render();
            }
            None if value.trim().is_empty() => {}
            None => self.add_line(key, value),
        }
    }

    pub fn set_line(&mut self, idx: usize, key: &str, value: &str) {
        if let Some(mut d) = self.body.get(idx).and_then(|l| l.directive()) {
            d.key = key.trim().to_string();
            d.value = value.trim().to_string();
            if d.sep.is_empty() {
                d.sep = " ".into();
            }
            self.body[idx].text = d.render();
        }
    }

    pub fn remove_line(&mut self, idx: usize) {
        if idx < self.body.len() {
            let removed = self.body.remove(idx);
            // If it was the last line of a file without a final line ending, keep it that way.
            if removed.eol.is_empty() {
                match self.body.last_mut() {
                    Some(prev) => prev.eol.clear(),
                    None => self.header.eol.clear(),
                }
            }
        }
    }

    /// New line after the last option line (before trailing blank and comment lines).
    pub fn add_line(&mut self, key: &str, value: &str) {
        let eol = self.eol();
        let indent = self.default_indent();
        let pos = self
            .body
            .iter()
            .rposition(|l| l.directive().is_some())
            .map(|p| p + 1)
            .unwrap_or(0);
        let mut new = Line::new(format!("{indent}{} {}", key.trim(), value.trim()), &eol);
        let prev = if pos == 0 {
            &mut self.header
        } else {
            &mut self.body[pos - 1]
        };
        if prev.eol.is_empty() {
            prev.eol = eol.clone();
            new.eol.clear();
        }
        self.body.insert(pos, new);
    }

    /// Note = comment lines right above the block, without `#`.
    pub fn notes_text(&self) -> String {
        self.notes
            .iter()
            .map(|l| {
                let t = l.text.trim_start().trim_start_matches('#');
                t.strip_prefix(' ').unwrap_or(t).to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn set_notes_text(&mut self, text: &str) {
        if text == self.notes_text() {
            return;
        }
        let eol = self.eol();
        let indent = self
            .notes
            .first()
            .map(|l| l.text[..l.text.len() - l.text.trim_start().len()].to_string())
            .unwrap_or_default();
        self.notes = if text.is_empty() {
            Vec::new()
        } else {
            text.split('\n')
                .map(|t| {
                    let t = t.trim_end_matches('\r');
                    if t.is_empty() {
                        Line::new(format!("{indent}#"), &eol)
                    } else {
                        Line::new(format!("{indent}# {t}"), &eol)
                    }
                })
                .collect()
        };
    }
}

/// Simple wildcard match as in ssh (`*`, `?`), ignoring case.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut mark) = (None::<usize>, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Case-sensitive wildcard match (for file names in includes).
pub fn wildcard_match_cs(pattern: &str, text: &str) -> bool {
    if cfg!(any(target_os = "windows", target_os = "macos")) {
        wildcard_match(pattern, text)
    } else {
        let p: Vec<char> = pattern.chars().collect();
        let t: Vec<char> = text.chars().collect();
        fn rec(p: &[char], t: &[char]) -> bool {
            match (p.first(), t.first()) {
                (None, None) => true,
                (Some('*'), _) => rec(&p[1..], t) || (!t.is_empty() && rec(p, &t[1..])),
                (Some('?'), Some(_)) => rec(&p[1..], &t[1..]),
                (Some(a), Some(b)) if a == b => rec(&p[1..], &t[1..]),
                _ => false,
            }
        }
        rec(&p, &t)
    }
}

/// Does a host name match the pattern list of a `Host` block (with negation)?
pub fn host_matches(patterns: &[String], host: &str) -> bool {
    let mut matched = false;
    for p in patterns {
        if let Some(neg) = p.strip_prefix('!') {
            if wildcard_match(neg, host) {
                return false;
            }
        } else if wildcard_match(p, host) {
            matched = true;
        }
    }
    matched
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../tests/fixtures/ssh/config");
    const EXTRA: &str = include_str!("../tests/fixtures/ssh/config.d/extra.conf");

    #[test]
    fn roundtrip_fixtures() {
        for s in [SAMPLE, EXTRA] {
            assert_eq!(ConfigFile::parse(s).serialize(), s);
        }
    }

    #[test]
    fn roundtrip_crlf_and_oddities() {
        let crlf = SAMPLE.replace('\n', "\r\n");
        let c = ConfigFile::parse(&crlf);
        assert_eq!(c.eol, "\r\n");
        assert_eq!(c.serialize(), crlf);
        for s in [
            "",
            "\n",
            "Host a",
            "  # c\n\tHOST=x y\n\tuser   = z  \n\n\n# end",
            "Host a\r\n  User b\nHost c\r\n",
            "Include x\n\n# n\nMatch host *\n  User q\n",
        ] {
            assert_eq!(ConfigFile::parse(s).serialize(), s, "{s:?}");
        }
    }

    #[test]
    fn structure() {
        let c = ConfigFile::parse(SAMPLE);
        let names: Vec<_> = c.blocks.iter().map(|b| b.patterns()).collect();
        assert_eq!(names, ["*", "web", "gateway", "database", "old-*"]);
        assert_eq!(c.blocks[2].notes_text(), "Jump host and the server behind it");
        assert!(c.blocks[0].is_pattern() && c.blocks[4].is_pattern());
        assert!(!c.blocks[1].is_pattern());
        assert_eq!(c.blocks[1].get("port").as_deref(), Some("2222"));
        assert_eq!(c.preamble_directives()[0].key, "Include");
    }

    #[test]
    fn edits_keep_format() {
        let crlf = SAMPLE.replace('\n', "\r\n");
        let mut c = ConfigFile::parse(&crlf);
        c.blocks[1].set("Port", "2200");
        c.blocks[1].set("ForwardAgent", "no");
        let out = c.serialize();
        assert!(out.contains("    Port 2200\r\n"));
        assert!(out.contains("    IdentitiesOnly yes\r\n    ForwardAgent no\r\n\r\n"));
        assert!(!out.contains("\r\r") && !out.replace("\r\n", "").contains('\n'));
        c.blocks[1].set("ForwardAgent", "");
        c.blocks[1].set("Port", "2222");
        assert_eq!(c.serialize(), crlf);

        c.blocks[2].set_notes_text("New note\nSecond line");
        assert!(c.serialize().contains("# New note\r\n# Second line\r\nHost gateway"));
    }

    #[test]
    fn add_move_duplicate_remove() {
        let mut c = ConfigFile::parse(EXTRA);
        let i = c.add_block("added", &[("HostName", "n.example.org")]);
        assert_eq!(i, 2);
        let s = c.serialize();
        assert!(
            s.ends_with("    Port 2200\n\nHost added\n    HostName n.example.org\n"),
            "{s}"
        );
        c.move_block(2, 0);
        let s = c.serialize();
        assert!(
            s.starts_with("Host added\n    HostName n.example.org\n\nHost mirror-a\n"),
            "{s}"
        );
        let d = c.duplicate_block(1, "mirror-a2");
        assert_eq!(c.blocks[d].patterns(), "mirror-a2");
        c.remove_block(d);
        c.remove_block(0);
        assert_eq!(ConfigFile::parse(&c.serialize()).blocks.len(), 2);

        // file without a final line ending
        let mut c = ConfigFile::parse("Host a\n  User b");
        c.blocks[0].set("Port", "22");
        assert_eq!(c.serialize(), "Host a\n  User b\n  Port 22");
        c.blocks[0].set("Port", "");
        assert_eq!(c.serialize(), "Host a\n  User b");
    }

    #[test]
    fn wildcards() {
        assert!(wildcard_match("old-*", "old-box"));
        assert!(wildcard_match("*", "x"));
        assert!(!wildcard_match("web-?", "web-ab"));
        assert!(host_matches(&["*".into(), "!database".into()], "web"));
        assert!(!host_matches(&["*".into(), "!database".into()], "database"));
        assert!(wildcard_match_cs("*.conf", "extra.conf"));
    }
}
