//! Collects the language files and, on Windows, embeds the icon in the executable.

use std::path::Path;
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=locales");
    let locales = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("locales");
    let mut files: Vec<_> = fs::read_dir(locales)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    let entries: String = files
        .iter()
        .map(|path| {
            println!("cargo:rerun-if-changed={}", path.display());
            let code = path.file_stem().unwrap().to_str().unwrap();
            format!("    ({code:?}, include_str!({:?})),\n", path.to_str().unwrap())
        })
        .collect();
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("languages.rs");
    fs::write(out, format!("const FILES: &[(&str, &str)] = &[\n{entries}];\n")).unwrap();

    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/icon/sshedit.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/icon/sshedit.ico")
            .compile()
            .unwrap();
    }
}
