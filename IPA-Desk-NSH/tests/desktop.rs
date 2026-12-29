//! The window's flows, without a real window, account, network or device: the
//! tools are the stand-ins next to this file.
use nsh_core::{
    Size,
    element::Root,
    platform::{Idiom, Os},
    prelude::*,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::{fs, path::PathBuf, sync::OnceLock, time::Duration};

struct Desk {
    app: Headless,
    state: tempfile::TempDir,
}

/// The state folder reaches the stand-ins by the environment, which a process
/// has one of: each test is a process of its own (see `alone`).
fn start(language: &str) -> Desk {
    let state = tempfile::tempdir().unwrap();
    static ONCE: OnceLock<()> = OnceLock::new();
    assert!(ONCE.set(()).is_ok(), "one window per process");
    // SAFETY: the test process has no other thread that reads it yet.
    unsafe {
        std::env::set_var("IPA_DESK_TOOLS", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/stand-ins"));
        std::env::set_var("IPA_DESK_STATE", state.path());
        std::env::set_var("HOME", state.path());
        std::env::set_var("TMPDIR", state.path());
    }
    fs::write(state.path().join("devices"), "00008140-001A2B3C4D5E\n").unwrap();
    let mut config = EngineConfig::new(Root::of::<ipa_desk::App>());
    config.viewport = Size::new(px(1000.0), px(740.0));
    config.environment.os = Os::MacOs;
    config.environment.idiom = Idiom::Desktop;
    config.environment.locale = nsh_core::platform::Locale::parse(language).unwrap();
    let mut app = Headless::start(config).unwrap();
    app.first_render().unwrap();
    Desk { app, state }
}

impl Desk {
    fn press(&mut self, id: &str) {
        self.app.press(&format!("id:{id}")).unwrap_or_else(|e| panic!("{id}: {e}\n{:?}", self.app.screen().texts()));
    }
    fn wait(&mut self, id: &str) {
        self.app
            .wait_for_within(id, Duration::from_secs(20))
            .unwrap_or_else(|e| panic!("{id}: {e}\n{:?}", self.app.screen().texts()));
    }
    fn says(&self, text: &str) -> bool {
        self.app.screen().texts().iter().any(|t| t.contains(text))
    }
    fn enabled(&self, id: &str) -> bool {
        self.app.screen().enabled(&format!("id:{id}")).unwrap()
    }
    fn find_app(&mut self) {
        self.app.type_text("id:query", "demo").unwrap();
        self.press("search");
        self.wait("id:app-333903271");
        self.press("app-333903271");
        self.wait("id:release-24");
        self.app.wait_for_gone("id:progress", Duration::from_secs(20)).unwrap();
    }
    fn installed(&self) -> Option<String> {
        fs::read_to_string(self.path("installed")).ok().map(|s| s.trim().to_owned())
    }
    fn path(&self, name: &str) -> PathBuf {
        self.state.path().join(name)
    }
}

/// Runs `test` in a process of its own.
fn alone(name: &str, test: impl FnOnce()) {
    if std::env::var_os("IPA_DESK_ALONE").is_some() {
        return test();
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env("IPA_DESK_ALONE", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn starts_in_the_systems_language_and_touches_nothing() {
    alone("starts_in_the_systems_language_and_touches_nothing", || {
        let mut desk = start("zh-Hans-CN");
        assert!(desk.says("选择应用") && desk.says("安装到 iPhone") && !desk.says("Choose an App"));
        for id in ["search", "find", "download", "prepare"] {
            assert!(!desk.enabled(id), "{id}");
        }
        desk.press("language");
        desk.app.settle();
        assert!(desk.says("Choose an App") && desk.says("Install on iPhone") && !desk.says("选择应用"));
    });
}

#[test]
fn finds_downloads_and_installs_only_when_confirmed() {
    alone("finds_downloads_and_installs_only_when_confirmed", || {
        let mut desk = start("en-US");
        fs::write(desk.path("installed"), "12.54").unwrap();
        desk.find_app();
        desk.press("release-24");
        desk.app.type_text("id:wanted", "12.31.1").unwrap();
        desk.press("find");
        desk.wait("id:release-3");
        desk.app.wait_for_gone("id:progress", Duration::from_secs(20)).unwrap();
        // Two releases have that version: the user says which.
        assert!(!desk.enabled("prepare"));
        desk.press("release-3");
        desk.press("prepare");
        desk.wait("id:confirm");
        assert!(desk.says("Downgrade") && desk.says("Installed now: 12.54"));
        assert_eq!(desk.installed().as_deref(), Some("12.54"));
        desk.press("confirm-install");
        desk.wait("id:notice");
        assert!(desk.says("Demo Social 12.31.1 is installed"));
        assert_eq!(desk.installed().as_deref(), Some("12.31.1"));
    });
}

#[test]
fn choosing_something_else_withdraws_the_confirmation() {
    alone("choosing_something_else_withdraws_the_confirmation", || {
        let mut desk = start("en-US");
        desk.find_app();
        desk.press("release-24");
        desk.press("prepare");
        desk.wait("id:confirm");
        desk.press("release-23");
        desk.app.wait_for_gone("id:confirm", Duration::from_secs(5)).unwrap();
        assert_eq!(desk.installed(), None);
    });
}

#[test]
fn tells_the_user_what_to_do_and_goes_on_after() {
    alone("tells_the_user_what_to_do_and_goes_on_after", || {
        let mut desk = start("zh-Hans-CN");
        desk.find_app();
        desk.press("release-24");
        fs::remove_file(desk.path("devices")).unwrap();
        desk.press("prepare");
        desk.wait("id:notice");
        assert!(desk.says("没有找到 iPhone"));
        fs::write(desk.path("devices"), "00008140-001A2B3C4D5E\n").unwrap();
        fs::write(desk.path("store-fails"), r#"{"error":"license is required","success":false}"#).unwrap();
        desk.press("retry");
        desk.wait("id:fix-store");
        assert!(desk.says("这个账号还没有获取过该应用"));
        desk.press("fix-store");
        assert_eq!(desk.app.screen().opened_urls(), ["https://apps.apple.com/app/id333903271"]);
        fs::remove_file(desk.path("store-fails")).unwrap();
        fs::write(desk.path("refuses"), "").unwrap();
        desk.press("retry");
        desk.wait("id:confirm");
        desk.press("confirm-install");
        desk.wait("id:fix-configurator");
        assert!(desk.says("iPhone 拒绝了安装") && desk.says("ApplicationVerificationFailed"));
        // Trying again checks and asks again; it does not install by itself.
        fs::remove_file(desk.path("refuses")).unwrap();
        desk.press("retry");
        desk.wait("id:confirm");
        assert_eq!(desk.installed(), None);
    });
}

#[test]
fn a_download_can_be_stopped() {
    alone("a_download_can_be_stopped", || {
        let mut desk = start("en-US");
        desk.find_app();
        desk.press("release-24");
        fs::write(desk.path("slow"), "").unwrap();
        desk.press("download");
        desk.wait("id:stop");
        desk.press("stop");
        desk.wait("id:notice");
        assert!(desk.says("Stopped"));
        let left = fs::read_dir(desk.path("Downloads/IPA Desk")).unwrap().count();
        assert_eq!(left, 0);
    });
}

fn quits(desk: &mut Desk) -> bool {
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < until {
        if desk.app.quit() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn closing_stops_a_download_and_then_quits() {
    alone("closing_stops_a_download_and_then_quits", || {
        let mut desk = start("en-US");
        desk.find_app();
        desk.press("release-24");
        fs::write(desk.path("slow"), "").unwrap();
        desk.press("download");
        desk.wait("id:stop");
        desk.app.press_window_close("main").unwrap();
        assert!(quits(&mut desk));
        assert_eq!(fs::read_dir(desk.path("Downloads/IPA Desk")).unwrap().count(), 0);
    });
}

#[test]
fn quitting_waits_for_an_installation() {
    alone("quitting_waits_for_an_installation", || {
        let mut desk = start("en-US");
        desk.find_app();
        desk.press("release-24");
        desk.press("prepare");
        desk.wait("id:confirm");
        fs::write(desk.path("slow-install"), "").unwrap();
        desk.press("confirm-install");
        desk.wait("id:progress");
        desk.app.quit_request().unwrap();
        desk.wait("id:notice");
        assert!(desk.says("cannot quit yet") && !desk.app.quit());
        desk.app.wait_for_gone("id:progress", Duration::from_secs(20)).unwrap();
        assert_eq!(desk.installed().as_deref(), Some("12.54"));
        desk.app.quit_request().unwrap();
        assert!(quits(&mut desk));
    });
}
