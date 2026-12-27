//! Look and feel: a calm, monochrome desktop app with a hint of neumorphism.
//! Buttons have very light double shadows, input fields are slightly sunken,
//! panels only differ in tone.

use eframe::egui::{
    self,
    epaint::{CornerRadius, Mesh, Shadow, Vertex, WHITE_UV},
    Color32, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Response, RichText, Sense, Shape,
    Stroke, Theme, Ui, Vec2,
};
use sshedit::icon;
use sshedit::t;
use std::path::PathBuf;
use std::sync::Arc;

// ------------------------------------------------------------------ Colors (monochrome)

pub const INK: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1B);
pub const TEXT_ON_DARK: Color32 = Color32::from_rgb(0xF3, 0xF2, 0xEE);
/// For real errors only.
pub const ERROR_RED: Color32 = Color32::from_rgb(0x8A, 0x3B, 0x32);

#[derive(Clone, Copy, Debug)]
pub struct Pal {
    pub dark: bool,
    pub canvas: Color32,
    pub sidebar: Color32,
    pub panel: Color32,
    pub field: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub line: Color32,
    pub select: Color32,
    pub shade: Color32,
    pub light: Color32,
}

impl Pal {
    pub fn light() -> Pal {
        Pal {
            dark: false,
            canvas: Color32::from_rgb(0xE9, 0xE8, 0xE3),
            sidebar: Color32::from_rgb(0xDF, 0xDE, 0xD8),
            panel: Color32::from_rgb(0xEE, 0xED, 0xE9),
            field: Color32::from_rgb(0xE5, 0xE4, 0xDF),
            text: INK,
            muted: Color32::from_rgb(0x5C, 0x5C, 0x58),
            line: Color32::from_rgb(0xD5, 0xD4, 0xCE),
            select: Color32::from_rgba_unmultiplied(0x1C, 0x1C, 0x1B, 24),
            shade: Color32::from_rgb(0xC9, 0xC7, 0xBF),
            light: Color32::from_white_alpha(178),
        }
    }
    pub fn dark() -> Pal {
        Pal {
            dark: true,
            canvas: Color32::from_rgb(0x23, 0x23, 0x22),
            sidebar: Color32::from_rgb(0x1C, 0x1C, 0x1B),
            panel: Color32::from_rgb(0x27, 0x27, 0x26),
            field: Color32::from_rgb(0x1F, 0x1F, 0x1E),
            text: TEXT_ON_DARK,
            muted: Color32::from_rgb(0xA8, 0xA7, 0xA0),
            line: Color32::from_rgb(0x30, 0x30, 0x2E),
            select: Color32::from_white_alpha(23),
            shade: Color32::from_black_alpha(140),
            light: Color32::from_white_alpha(14),
        }
    }
    pub fn of(ui: &Ui) -> Pal {
        if ui.visuals().dark_mode {
            Pal::dark()
        } else {
            Pal::light()
        }
    }
}

// ------------------------------------------------------------------ Fonts

fn font_candidates(mono: bool) -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(target_os = "macos")]
    {
        let base = PathBuf::from("/System/Library/Fonts");
        if mono {
            v.push(base.join("SFNSMono.ttf"));
            v.push(base.join("Menlo.ttc"));
        } else {
            v.push(base.join("SFNS.ttf"));
            v.push(base.join("Helvetica.ttc"));
        }
    }
    #[cfg(windows)]
    {
        if let Some(root) = std::env::var_os("WINDIR") {
            let base = PathBuf::from(root).join("Fonts");
            v.push(base.join(if mono { "consola.ttf" } else { "segoeui.ttf" }));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let base = PathBuf::from("/usr/share/fonts/truetype");
        if mono {
            v.push(base.join("dejavu").join("DejaVuSansMono.ttf"));
        } else {
            v.push(base.join("noto").join("NotoSans-Regular.ttf"));
            v.push(base.join("dejavu").join("DejaVuSans.ttf"));
        }
    }
    let _ = mono;
    v
}

/// Text font: Inter (static, made for small screen sizes, OFL, see
/// assets/fonts/LICENSE-Inter.txt). The variable system font SF looks jagged in egui on
/// 1x displays, because egui only uses its default instance without Apple's optical sizing.
/// Monospace stays the system font (Menlo/Consolas), with egui's fonts as fallback.
pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "inter".to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    if let Some(f) = fonts.families.get_mut(&FontFamily::Proportional) {
        f.insert(0, "inter".to_string());
    }
    if let Some(bytes) = font_candidates(true).into_iter().find_map(|p| std::fs::read(p).ok()) {
        fonts
            .font_data
            .insert("system-mono".to_string(), Arc::new(FontData::from_owned(bytes)));
        if let Some(f) = fonts.families.get_mut(&FontFamily::Monospace) {
            f.insert(0, "system-mono".to_string());
        }
    }
    ctx.set_fonts(fonts);
}

// ------------------------------------------------------------------ Style

fn style_for(v: &mut egui::Visuals, p: &Pal) {
    v.panel_fill = p.canvas;
    v.window_fill = p.canvas;
    v.extreme_bg_color = p.field;
    v.text_edit_bg_color = Some(p.field);
    v.code_bg_color = p.field;
    v.faint_bg_color = p.panel;
    v.weak_text_color = Some(p.muted);
    v.hyperlink_color = p.text;
    v.selection.bg_fill = p.select;
    v.selection.stroke = Stroke::new(1.0, p.text);
    v.text_cursor.stroke = Stroke::new(2.0, p.text);
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_shadow = Shadow {
        offset: [4, 8],
        blur: 24,
        spread: 0,
        color: if p.dark {
            Color32::from_black_alpha(140)
        } else {
            Color32::from_rgba_unmultiplied(0x60, 0x5E, 0x58, 60)
        },
    };
    v.popup_shadow = Shadow {
        offset: [2, 4],
        blur: 10,
        spread: 0,
        color: if p.dark {
            Color32::from_black_alpha(120)
        } else {
            Color32::from_rgba_unmultiplied(0x60, 0x5E, 0x58, 50)
        },
    };
    let (inactive, hovered, active) = if p.dark {
        (
            Color32::from_rgb(0x2C, 0x2C, 0x2A),
            Color32::from_rgb(0x33, 0x33, 0x31),
            Color32::from_rgb(0x3A, 0x3A, 0x38),
        )
    } else {
        (
            Color32::from_rgb(0xE2, 0xE1, 0xDB),
            Color32::from_rgb(0xDA, 0xD9, 0xD3),
            Color32::from_rgb(0xD0, 0xCF, 0xC9),
        )
    };
    for (w, fill) in [
        (&mut v.widgets.noninteractive, p.canvas),
        (&mut v.widgets.inactive, inactive),
        (&mut v.widgets.hovered, hovered),
        (&mut v.widgets.active, active),
        (&mut v.widgets.open, hovered),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.fg_stroke = Stroke::new(1.0, p.text);
        w.corner_radius = CornerRadius::same(6);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.line);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.muted);
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.text);
    v.widgets.open.bg_stroke = Stroke::new(1.0, p.muted);
}

pub fn setup_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(10.0, 4.0);
        s.spacing.interact_size.y = 26.0;
        s.visuals.window_corner_radius = CornerRadius::same(10);
        s.visuals.menu_corner_radius = CornerRadius::same(6);
        s.text_styles
            .insert(egui::TextStyle::Heading, FontId::new(18.0, FontFamily::Proportional));
        s.text_styles
            .insert(egui::TextStyle::Body, FontId::new(13.5, FontFamily::Proportional));
        s.text_styles
            .insert(egui::TextStyle::Button, FontId::new(13.5, FontFamily::Proportional));
        s.text_styles
            .insert(egui::TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace));
        s.text_styles
            .insert(egui::TextStyle::Small, FontId::new(12.0, FontFamily::Proportional));
    });
    ctx.style_mut_of(Theme::Light, |s| style_for(&mut s.visuals, &Pal::light()));
    ctx.style_mut_of(Theme::Dark, |s| style_for(&mut s.visuals, &Pal::dark()));
}

pub fn theme_pref(name: &str) -> egui::ThemePreference {
    match name {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    }
}

// ------------------------------------------------------------------ Depth (just a hint)

fn vtx(pos: Pos2, color: Color32) -> Vertex {
    Vertex {
        pos,
        uv: WHITE_UV,
        color,
    }
}

fn outline(rect: Rect, r: f32) -> Vec<(Pos2, Vec2)> {
    let r = r.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let seg = 6;
    let corners = [
        (Pos2::new(rect.min.x + r, rect.min.y + r), 180.0f32),
        (Pos2::new(rect.max.x - r, rect.min.y + r), 270.0),
        (Pos2::new(rect.max.x - r, rect.max.y - r), 0.0),
        (Pos2::new(rect.min.x + r, rect.max.y - r), 90.0),
    ];
    let mut pts = Vec::new();
    for (c, start) in corners {
        for i in 0..=seg {
            let a = (start + 90.0 * i as f32 / seg as f32).to_radians();
            pts.push((c, Vec2::new(a.cos(), a.sin())));
        }
    }
    pts
}

/// Fine inner shadow at the top left (sunken), barely any light at the bottom right.
pub fn inset(rect: Rect, r: f32, depth: f32, pal: &Pal) -> Shape {
    let r = r.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let pts = outline(rect, r);
    let dir = Vec2::new(-0.707, -0.707);
    let dark = if pal.dark {
        Color32::from_black_alpha(150)
    } else {
        Color32::from_rgb(0xB9, 0xB7, 0xAF)
    };
    let mut mesh = Mesh::default();
    for (c, n) in &pts {
        let s = n.dot(dir);
        let edge = if s >= 0.0 {
            dark.gamma_multiply(s.min(1.0) * 0.9)
        } else {
            pal.light.gamma_multiply((-s).min(1.0) * 0.6)
        };
        mesh.vertices.push(vtx(*c + *n * r, edge));
        mesh.vertices
            .push(vtx(*c + *n * (r - depth).max(-depth), Color32::TRANSPARENT));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.add_triangle(i * 2, j * 2, i * 2 + 1);
        mesh.add_triangle(j * 2, j * 2 + 1, i * 2 + 1);
    }
    Shape::mesh(mesh)
}

fn soft(rect: Rect, r: f32, off: [i8; 2], blur: u8, color: Color32) -> Shape {
    Shape::Rect(
        Shadow {
            offset: off,
            blur,
            spread: 0,
            color,
        }
        .as_shape(rect, CornerRadius::same(r as u8)),
    )
}

/// Very light double shadow for buttons: dark 1/1/3, light -1/-1/2.
pub fn button_shadows(rect: Rect, r: f32, pal: &Pal) -> Vec<Shape> {
    vec![
        soft(rect, r, [1, 1], 3, pal.shade),
        soft(rect, r, [-1, -1], 2, pal.light),
    ]
}

pub fn focus_ring(rect: Rect, r: f32, pal: &Pal) -> Shape {
    Shape::Rect(egui::epaint::RectShape::stroke(
        rect.expand(2.0),
        CornerRadius::same((r + 2.0) as u8),
        Stroke::new(2.0, pal.text),
        egui::StrokeKind::Outside,
    ))
}

// ------------------------------------------------------------------ LEDs (dots instead of warning colors)

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Led {
    Off,
    On,
    /// for real errors only
    Error,
}

pub fn led_shapes(center: Pos2, state: Led, pal: &Pal) -> Vec<Shape> {
    let socket = Rect::from_center_size(center, Vec2::splat(10.0));
    let mut v = vec![
        Shape::circle_filled(center, 5.0, pal.field),
        inset(socket, 5.0, 2.0, pal),
    ];
    match state {
        Led::Off => {}
        Led::On => v.push(Shape::circle_filled(center, 3.0, pal.text)),
        Led::Error => v.push(Shape::circle_filled(center, 3.0, ERROR_RED)),
    }
    v
}

pub fn led(ui: &mut Ui, state: Led) -> Response {
    let pal = Pal::of(ui);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
    ui.painter().extend(led_shapes(rect.center(), state, &pal));
    resp
}

// ------------------------------------------------------------------ Widgets

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Normal,
    Primary,
    Small,
}

pub fn button(ui: &mut Ui, label: &str) -> Response {
    btn(ui, label, true, Kind::Normal)
}

pub fn small(ui: &mut Ui, label: &str) -> Response {
    btn(ui, label, true, Kind::Small)
}

/// Desktop button (6 px radius, about 26 px high) with a light double shadow, sunken when pressed.
pub fn btn(ui: &mut Ui, label: &str, enabled: bool, kind: Kind) -> Response {
    let pal = Pal::of(ui);
    let small = kind == Kind::Small;
    let primary = kind == Kind::Primary;
    let font = FontId::proportional(if small { 12.0 } else { 13.5 });
    let text_color = if !enabled {
        pal.muted.gamma_multiply(0.7)
    } else if primary {
        if pal.dark {
            INK
        } else {
            TEXT_ON_DARK
        }
    } else {
        pal.text
    };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, text_color);
    let pad = if small {
        Vec2::new(8.0, 2.0)
    } else {
        Vec2::new(12.0, 5.0)
    };
    let size = Vec2::new(
        galley.size().x + 2.0 * pad.x,
        (galley.size().y + 2.0 * pad.y).max(if small { 22.0 } else { 26.0 }),
    );
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let r = 6.0;
        let hovered = enabled && resp.hovered();
        let pressed = enabled && resp.is_pointer_button_down_on();
        let base = if primary && enabled {
            match (pal.dark, hovered) {
                (false, false) => INK,
                (false, true) => Color32::from_rgb(0x2A, 0x2A, 0x29),
                (true, false) => TEXT_ON_DARK,
                (true, true) => Color32::WHITE,
            }
        } else if hovered {
            ui.visuals().widgets.hovered.weak_bg_fill
        } else {
            ui.visuals().widgets.inactive.weak_bg_fill
        };
        if enabled && !pressed {
            p.extend(button_shadows(rect, r, &pal));
        }
        p.rect_filled(rect, r, if enabled { base } else { pal.canvas });
        if pressed {
            p.add(inset(rect, r, 3.0, &pal));
        }
        if !enabled {
            p.rect_stroke(rect, r, Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);
        }
        let pos = rect.center() - galley.size() / 2.0 + Vec2::new(0.0, if pressed { 0.5 } else { 0.0 });
        p.galley(pos, galley, text_color);
        if resp.has_focus() {
            p.add(focus_ring(rect, r, &pal));
        }
    }
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    resp
}

/// Small switch (e.g. Form | Raw text): a sunken bed,
/// with the selected option slightly raised.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    id_salt: &str,
    current: &mut T,
    options: &[(T, &str, Option<Icon>)],
) -> bool {
    segmented_ex(ui, id_salt, current, options, true)
}

pub fn segmented_ex<T: PartialEq + Copy>(
    ui: &mut Ui,
    id_salt: &str,
    current: &mut T,
    options: &[(T, &str, Option<Icon>)],
    enabled: bool,
) -> bool {
    let pal = Pal::of(ui);
    let font = FontId::proportional(13.5);
    let (pad, h) = (2.0, 22.0);
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, l, icon)| {
            ui.painter()
                .layout_no_wrap(l.to_string(), font.clone(), pal.text)
                .size()
                .x
                + 20.0
                + if icon.is_some() { 18.0 } else { 0.0 }
        })
        .collect();
    let total = Vec2::new(widths.iter().sum::<f32>() + pad * 2.0, h + pad * 2.0);
    let (rect, _) = ui.allocate_exact_size(total, Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, 7.0, pal.field);
    p.add(inset(rect, 7.0, 3.0, &pal));
    let mut changed = false;
    let mut x = rect.left() + pad;
    let id = ui.make_persistent_id(id_salt);
    for (i, ((value, label, icon), w)) in options.iter().zip(widths).enumerate() {
        let seg = Rect::from_min_size(Pos2::new(x, rect.top() + pad), Vec2::new(w, h));
        x += w;
        let resp = ui.interact(seg, id.with(i), if enabled { Sense::click() } else { Sense::hover() });
        let selected = *current == *value;
        if selected {
            p.extend(button_shadows(seg, 5.0, &pal));
            p.rect_filled(
                seg,
                5.0,
                if pal.dark {
                    Color32::from_rgb(0x3A, 0x3A, 0x38)
                } else {
                    Color32::from_rgb(0xF5, 0xF4, 0xF0)
                },
            );
        } else if enabled && resp.hovered() {
            p.rect_filled(seg, 5.0, pal.select);
        }
        let color = if selected { pal.text } else { pal.muted };
        let mut tx = seg.left() + 10.0;
        if let Some(ic) = icon {
            paint_icon(
                &p,
                Rect::from_center_size(Pos2::new(tx + 6.0, seg.center().y), Vec2::splat(13.0)),
                *ic,
                color,
            );
            tx += 18.0;
        }
        p.text(
            Pos2::new(tx, seg.center().y),
            egui::Align2::LEFT_CENTER,
            *label,
            font.clone(),
            color,
        );
        if enabled && resp.clicked() && !selected {
            *current = *value;
            changed = true;
        }
        let resp = if enabled {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            resp
        };
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, selected, *label));
    }
    changed
}

fn finish_field(ui: &mut Ui, idx: egui::layers::ShapeIdx, resp: &Response, pal: &Pal) {
    let r = 6.0;
    let mut v = vec![
        Shape::rect_filled(resp.rect, r, pal.field),
        inset(resp.rect, r, 3.0, pal),
    ];
    if resp.has_focus() {
        v.push(focus_ring(resp.rect, r, pal));
    }
    ui.painter().set(idx, Shape::Vec(v));
}

/// Input field (about 28 px), slightly sunken.
pub fn field(ui: &mut Ui, value: &mut String, width: f32, hint: &str) -> Response {
    let pal = Pal::of(ui);
    let idx = ui.painter().add(Shape::Noop);
    let resp = ui.add(
        egui::TextEdit::singleline(value)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 5)))
            .margin(egui::Margin::symmetric(8, 5))
            .desired_width((width - 16.0).max(30.0))
            .text_color(pal.text)
            .hint_text(RichText::new(hint.to_string()).color(pal.muted)),
    );
    finish_field(ui, idx, &resp, &pal);
    resp
}

pub fn password(ui: &mut Ui, value: &mut String, width: f32, hint: &str) -> Response {
    let pal = Pal::of(ui);
    let idx = ui.painter().add(Shape::Noop);
    let resp = ui.add(
        egui::TextEdit::singleline(value)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 5)))
            .margin(egui::Margin::symmetric(8, 5))
            .password(true)
            .desired_width((width - 16.0).max(30.0))
            .text_color(pal.text)
            .hint_text(RichText::new(hint.to_string()).color(pal.muted)),
    );
    finish_field(ui, idx, &resp, &pal);
    resp
}

pub fn multiline(ui: &mut Ui, value: &mut String, width: f32, rows: usize, hint: &str) -> Response {
    let pal = Pal::of(ui);
    let idx = ui.painter().add(Shape::Noop);
    let resp = ui.add(
        egui::TextEdit::multiline(value)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 5)))
            .margin(egui::Margin::symmetric(8, 5))
            .desired_rows(rows)
            .desired_width((width - 16.0).max(30.0))
            .text_color(pal.text)
            .hint_text(RichText::new(hint.to_string()).color(pal.muted)),
    );
    finish_field(ui, idx, &resp, &pal);
    resp
}

/// Desktop-style drop-down with a light shadow.
pub fn combo<R>(ui: &mut Ui, id_salt: &str, selected: &str, width: f32, add: impl FnOnce(&mut Ui) -> R) -> Response {
    let pal = Pal::of(ui);
    let idx = ui.painter().add(Shape::Noop);
    let resp = ui
        .scope(|ui| {
            egui::ComboBox::from_id_salt(id_salt)
                .width(width)
                .selected_text(selected)
                .show_ui(ui, add)
                .response
        })
        .inner;
    ui.painter().set(idx, Shape::Vec(button_shadows(resp.rect, 6.0, &pal)));
    resp
}

/// Very flat group background (tone only).
pub fn group<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = Pal::of(ui);
    egui::Frame::new()
        .fill(pal.panel)
        .corner_radius(8)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Sunken area (raw text, diff, table).
pub fn sunken<R>(ui: &mut Ui, margin: i8, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = Pal::of(ui);
    let idx = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let r = inner.response.rect;
    ui.painter().set(
        idx,
        Shape::Vec(vec![Shape::rect_filled(r, 8.0, pal.field), inset(r, 8.0, 4.0, &pal)]),
    );
    inner.inner
}

/// Small section heading.
pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(title).strong().color(Pal::of(ui).text));
    ui.add_space(2.0);
}

// ------------------------------------------------------------------ Icons

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Hosts,
    Keys,
    KnownHosts,
    Settings,
}

pub fn paint_icon(p: &Painter, rect: Rect, which: Icon, color: Color32) {
    use egui::epaint::CornerRadiusF32;
    let c = rect.center();
    let s = rect.width().min(rect.height()) / 16.0;
    let st = Stroke::new(1.5 * s.max(0.8), color);
    let r = |x: f32, y: f32, w: f32, h: f32| {
        Rect::from_min_size(Pos2::new(c.x + x * s, c.y + y * s), Vec2::new(w * s, h * s))
    };
    match which {
        Icon::Hosts => {
            for y in [-6.5, -1.5, 3.5] {
                let rr = r(-6.5, y, 13.0, 4.0);
                p.rect_stroke(rr, CornerRadiusF32::same(1.5 * s), st, egui::StrokeKind::Middle);
                p.circle_filled(Pos2::new(rr.right() - 2.5 * s, rr.center().y), 0.9 * s, color);
            }
        }
        Icon::Keys => {
            let s = rect.width().min(rect.height()) / icon::BOX;
            let at = |x: f32, y: f32| c + (Vec2::new(x, y) - Vec2::splat(icon::BOX / 2.0)) * s;
            let [x, y] = icon::RING_CENTER;
            p.circle_stroke(at(x, y), icon::RING_RADIUS * s, Stroke::new(icon::STROKE * s, color));
            for [left, top, right, bottom] in icon::BARS {
                p.rect_filled(Rect::from_min_max(at(left, top), at(right, bottom)), 0.0, color);
            }
        }
        Icon::KnownHosts => {
            let pts = vec![
                Pos2::new(c.x, c.y - 7.0 * s),
                Pos2::new(c.x + 6.0 * s, c.y - 4.5 * s),
                Pos2::new(c.x + 5.0 * s, c.y + 3.0 * s),
                Pos2::new(c.x, c.y + 7.0 * s),
                Pos2::new(c.x - 5.0 * s, c.y + 3.0 * s),
                Pos2::new(c.x - 6.0 * s, c.y - 4.5 * s),
            ];
            p.add(Shape::closed_line(pts, st));
            p.line_segment(
                [Pos2::new(c.x - 2.5 * s, c.y), Pos2::new(c.x - 0.5 * s, c.y + 2.2 * s)],
                st,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - 0.5 * s, c.y + 2.2 * s),
                    Pos2::new(c.x + 3.0 * s, c.y - 2.0 * s),
                ],
                st,
            );
        }
        Icon::Settings => {
            p.circle_stroke(c, 2.4 * s, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = Vec2::new(a.cos(), a.sin());
                p.line_segment([c + d * 4.6 * s, c + d * 7.0 * s], Stroke::new(2.2 * s, color));
            }
            p.circle_stroke(c, 5.2 * s, st);
        }
    }
}

/// Small app icon, the same as in the Dock and the task bar.
pub fn paint_logo(p: &Painter, rect: Rect, pal: &Pal) {
    let color = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    let radius = rect.width() * icon::TILE_RADIUS;
    p.extend(button_shadows(rect, radius, pal));
    p.rect_filled(rect, radius, color(icon::DARK));
    if pal.dark {
        p.rect_stroke(rect, radius, Stroke::new(1.0, pal.line), egui::StrokeKind::Outside);
    }
    let key = Rect::from_center_size(rect.center(), rect.size() * icon::KEY_SCALE);
    paint_icon(p, key, Icon::Keys, color(icon::LIGHT));
}

/// Window and task bar icon. On macOS the Dock takes the sharper icon from the app bundle,
/// which any icon set here would replace.
pub fn app_icon() -> egui::IconData {
    if cfg!(target_os = "macos") {
        return egui::IconData::default();
    }
    let size = 256;
    egui::IconData {
        rgba: icon::render(size, 0.0),
        width: size,
        height: size,
    }
}

// ------------------------------------------------------------------ Compact controls

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Glyph {
    Plus,
    Dots,
    Copy,
}

fn paint_glyph(p: &Painter, rect: Rect, g: Glyph, color: Color32) {
    let c = rect.center();
    let st = Stroke::new(1.5, color);
    match g {
        Glyph::Plus => {
            p.line_segment([c - Vec2::new(5.0, 0.0), c + Vec2::new(5.0, 0.0)], st);
            p.line_segment([c - Vec2::new(0.0, 5.0), c + Vec2::new(0.0, 5.0)], st);
        }
        Glyph::Dots => {
            for dx in [-5.0, 0.0, 5.0] {
                p.circle_filled(c + Vec2::new(dx, 0.0), 1.6, color);
            }
        }
        Glyph::Copy => {
            let a = Rect::from_min_size(c + Vec2::new(-5.0, -5.0), Vec2::new(7.0, 8.0));
            let b = a.translate(Vec2::new(3.0, 3.0));
            p.rect_stroke(a, 1.5, st, egui::StrokeKind::Middle);
            p.rect_stroke(b, 1.5, st, egui::StrokeKind::Middle);
        }
    }
}

/// Small square button with a symbol. `active` draws it slightly pressed.
pub fn icon_btn(ui: &mut Ui, glyph: Glyph, enabled: bool, active: bool) -> Response {
    let pal = Pal::of(ui);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let hovered = enabled && resp.hovered();
        let pressed = enabled && (resp.is_pointer_button_down_on() || active);
        let fill = if hovered {
            ui.visuals().widgets.hovered.weak_bg_fill
        } else {
            ui.visuals().widgets.inactive.weak_bg_fill
        };
        if enabled && !pressed {
            p.extend(button_shadows(rect, 6.0, &pal));
        }
        p.rect_filled(rect, 6.0, if enabled { fill } else { pal.canvas });
        if pressed {
            p.add(inset(rect, 6.0, 3.0, &pal));
        }
        if !enabled {
            p.rect_stroke(rect, 6.0, Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);
        }
        paint_glyph(
            p,
            rect,
            glyph,
            if enabled {
                pal.text
            } else {
                pal.muted.gamma_multiply(0.7)
            },
        );
        if resp.has_focus() {
            p.add(focus_ring(rect, 6.0, &pal));
        }
    }
    let label = match glyph {
        Glyph::Plus => "Neu",
        Glyph::Dots => "Weitere Aktionen",
        Glyph::Copy => "Kopieren",
    };
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    resp
}

/// Small copy symbol without a frame (right next to a value).
pub fn copy_glyph(ui: &mut Ui) -> Response {
    let pal = Pal::of(ui);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, pal.select);
    }
    paint_glyph(
        ui.painter(),
        rect,
        Glyph::Copy,
        if resp.hovered() { pal.text } else { pal.muted },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Input field with a drop-down arrow: pick from `options` or type freely.
pub fn combo_field(ui: &mut Ui, value: &mut String, options: &[String], width: f32, hint: &str) -> Response {
    let pal = Pal::of(ui);
    let idx = ui.painter().add(Shape::Noop);
    let inner = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let mut resp = ui.add(
            egui::TextEdit::singleline(value)
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 5)))
                .margin(egui::Margin::symmetric(8, 5))
                .desired_width((width - 40.0).max(30.0))
                .text_color(pal.text)
                .hint_text(RichText::new(hint.to_string()).color(pal.muted)),
        );
        let (arect, aresp) = ui.allocate_exact_size(Vec2::new(24.0, resp.rect.height()), Sense::click());
        let col = if aresp.hovered() { pal.text } else { pal.muted };
        let c = arect.center();
        ui.painter().add(Shape::convex_polygon(
            vec![
                c + Vec2::new(-4.0, -2.0),
                c + Vec2::new(4.0, -2.0),
                c + Vec2::new(0.0, 3.0),
            ],
            col,
            Stroke::NONE,
        ));
        let aresp = aresp.on_hover_cursor(egui::CursorIcon::PointingHand);
        egui::Popup::menu(&aresp).show(|ui| {
            ui.set_min_width(width - 16.0);
            if options.is_empty() {
                ui.label(RichText::new(t!("common.no_suggestions")).color(pal.muted));
            }
            for o in options {
                if ui.selectable_label(value == o, o).clicked() {
                    *value = o.clone();
                    resp.mark_changed();
                }
            }
        });
        (resp, arect)
    });
    let (resp, arect) = inner.inner;
    let rect = resp.rect.union(arect);
    let mut v = vec![Shape::rect_filled(rect, 6.0, pal.field), inset(rect, 6.0, 3.0, &pal)];
    if resp.has_focus() {
        v.push(focus_ring(rect, 6.0, &pal));
    }
    ui.painter().set(idx, Shape::Vec(v));
    resp
}

/// Note right at the field: dot plus one line of text (full text in the tooltip).
pub fn field_note(ui: &mut Ui, state: Led, text: &str) {
    let pal = Pal::of(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        led(ui, state);
        ui.add(
            egui::Label::new(
                RichText::new(text)
                    .small()
                    .color(if state == Led::Off { pal.muted } else { pal.text }),
            )
            .truncate(),
        )
        .on_hover_text(text);
    });
}
