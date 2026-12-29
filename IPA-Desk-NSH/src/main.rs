#[cfg(target_os = "macos")]
fn main() -> impl std::process::Termination {
    use nsh_platform_macos::{AppOptions, AppSource, Root, run_app};
    let options = AppOptions {
        app_id: ipa_desk::APP_ID.to_owned(),
        title: "IPA Desk".to_owned(),
        size: (1000, 740),
        #[cfg(debug_assertions)]
        background: std::env::args_os().any(|s| s == "--snapshot"),
        ..Default::default()
    };
    run_app(AppSource::Rust(Root::of::<ipa_desk::App>().app_id(ipa_desk::APP_ID)), options)
}

#[cfg(not(target_os = "macos"))]
fn main() -> std::process::ExitCode {
    eprintln!("IPA Desk needs macOS 14 or later. / IPA Desk 需要 macOS 14 或更高版本。");
    std::process::ExitCode::FAILURE
}
