//! Debug builds only: `--snapshot <file.png>` saves a picture of this app's own
//! window and quits. `--press a,b,c` presses through a flow first, and
//! `--query <text>` / `--wanted <text>` fill the two boxes. Use it with
//! `IPA_DESK_TOOLS` pointing at stand-in tools.
use crate::{
    state::{Task, Ui},
    text::Lang,
};
use nsh_core::{element::desktop, prelude::*};
use nsh_platform_macos::{
    objc2::MainThreadMarker,
    objc2_app_kit::{NSApplication, NSBitmapImageFileType},
    objc2_foundation::NSDictionary,
};
use std::time::Duration;

fn option(name: &str) -> Option<String> {
    std::env::args().skip_while(|s| s != name).nth(1)
}

pub fn start(ui: Ui) {
    let Some(path) = option("--snapshot") else { return };
    if std::env::args().any(|s| s == "--light") {
        set_color_scheme(Appearance::Light);
    }
    spawn(async move {
        if let Some(lang) = option("--lang").and_then(|l| Lang::from_code(&l)) {
            ui.lang.set(lang);
        }
        for step in option("--press").unwrap_or_default().split(',').filter(|s| !s.is_empty()) {
            match step {
                "search" => {
                    ui.query.set(option("--query").unwrap_or_default());
                    ui.start(Task::Search);
                }
                "app" => ui.results.get_untracked().first().cloned().into_iter().for_each(|a| ui.choose_app(a)),
                "find" => {
                    ui.wanted.set(option("--wanted").unwrap_or_default());
                    ui.start(Task::Find);
                }
                "release" => {
                    let shown =
                        ui.found.get_untracked().map(|(_, f)| f.matches).unwrap_or_else(|| ui.releases.get_untracked());
                    shown.first().cloned().into_iter().for_each(|r| ui.choose_release(r));
                }
                "devices" => ui.start(Task::Devices),
                "prepare" => ui.start(Task::Prepare),
                "install" => ui.start(Task::Install),
                other => eprintln!("unknown step {other}"),
            }
            timer(Duration::from_millis(150)).await;
            while !std::env::args().any(|s| s == "--busy") && ui.task.get_untracked().is_some() {
                timer(Duration::from_millis(50)).await;
            }
        }
        timer(Duration::from_millis(900)).await;
        match run_on_main_thread(picture).await {
            Ok(Some(png)) => std::fs::write(path, png).unwrap_or_else(|e| eprintln!("snapshot: {e}")),
            _ => eprintln!("snapshot: no window"),
        }
        desktop::quit();
    });
}

fn picture() -> Option<Vec<u8>> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    let windows = app.windows();
    let window = windows.iter().filter(|w| w.isVisible()).max_by_key(|w| w.frame().size.width as u32)?;
    let view = window.contentView()?;
    let rect = view.bounds();
    let image = view.bitmapImageRepForCachingDisplayInRect(rect)?;
    view.cacheDisplayInRect_toBitmapImageRep(rect, &image);
    // SAFETY: no format-specific properties, so the key and value types hold.
    let png = unsafe { image.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())? };
    Some(png.to_vec())
}
