#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! sshedit: a small desktop editor for SSH configuration and keys.
//!
//! Usage: `sshedit [--dir <folder>] [--screenshot <file.png>]`

mod app;
mod chrome;
mod style;
mod view_hosts;
mod view_other;

use eframe::egui;
use sshedit::i18n;
use sshedit::settings::Settings;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    // Working folder for this start only; the saved setting stays unchanged.
    let dir = value("--dir").map(PathBuf::from);
    let shot = value("--screenshot").map(PathBuf::from);
    if shot.is_some() && dir.is_none() {
        eprintln!("--screenshot needs --dir <folder>, so that no real hosts end up in the picture.");
        std::process::exit(2);
    }

    let settings = if shot.is_some() {
        Settings::default()
    } else {
        Settings::load()
    };
    i18n::set_language(&value("--lang").unwrap_or_else(|| settings.language.clone()));
    let size = settings.window_size.unwrap_or([1280.0, 800.0]);
    let size = if shot.is_some() { [1280.0, 800.0] } else { size };

    let mut vp = egui::ViewportBuilder::default()
        .with_title("sshedit")
        .with_app_id("sshedit")
        .with_inner_size(size)
        .with_min_inner_size([960.0, 580.0])
        .with_icon(style::app_icon());
    if shot.is_some() {
        vp = vp.with_active(false);
        #[cfg(windows)]
        {
            vp = vp.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    if shot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }

    // Optional start view (e.g. for screenshots):
    // --view hosts|raw|keys|known_hosts|settings|about|menu   --theme light|dark   --lang <code>
    let theme = value("--theme");
    let start_view = value("--view");

    let shot_for_app = shot.clone();
    let result = eframe::run_native(
        "sshedit",
        options,
        Box::new(move |cc| {
            let mut a = app::App::new(cc, settings, dir, shot_for_app);
            match start_view.as_deref() {
                Some("raw") => a.tab = app::DetailTab::Raw,
                Some("keys") => a.view = app::View::Keys,
                Some("known_hosts") => a.view = app::View::KnownHosts,
                Some("settings") => a.view = app::View::Settings,
                Some("about") => a.dialog = app::Dialog::About,
                Some("menu") => a.force_menu = true,
                _ => {}
            }
            if let Some(t) = theme.as_deref() {
                cc.egui_ctx.set_theme(style::theme_pref(t));
            }
            Ok(Box::new(a))
        }),
    );
    if let Some(p) = shot {
        if !p.is_file() {
            eprintln!("The screenshot was not saved: {}", p.display());
            std::process::exit(1);
        }
    }
    result
}
