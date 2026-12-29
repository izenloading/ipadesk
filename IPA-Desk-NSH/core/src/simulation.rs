//! The whole flow against stand-in tools: no USB device, account or network.
use super::*;
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const IPAD_ONLY: &str = "<key>UIDeviceFamily</key><array><integer>2</integer></array>";

fn script(dir: &Path, name: &str, body: &str) {
    let p = dir.join(name);
    fs::write(&p, format!("#!/bin/sh\nset -eu\ncd \"$(dirname \"$0\")\"\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).unwrap();
}

fn info(version: &str, build: &str, extra: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.example.demo</string>
<key>CFBundleDisplayName</key><string>Demo</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
<key>CFBundleVersion</key><string>{build}</string>
<key>MinimumOSVersion</key><string>16.0</string>{extra}</dict></plist>"#
    )
}

fn ipa(path: &Path, extra: &str) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("Payload/demo.app/Info.plist", options).unwrap();
    zip.write_all(info("2.3", "41", extra).as_bytes()).unwrap();
    zip.start_file("Payload/demo.app/SC_Info/demo.sinf", options).unwrap();
    zip.write_all(b"license").unwrap();
    zip.finish().unwrap();
}

struct World {
    dir: tempfile::TempDir,
    app: App,
    release: Release,
    job: Job,
}

impl World {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        process::use_test_tools(p);
        ipa(&p.join("fixture.ipa"), "");
        fs::write(p.join("devices"), "DDDDDDDD11\n").unwrap();
        fs::write(p.join("os"), "17.1").unwrap();
        fs::write(p.join("none"), "<plist version=\"1.0\"><array/></plist>").unwrap();
        script(p, "idevice_id", "test \"$1\" = -l\ncat devices");
        script(
            p,
            "ideviceinfo",
            r#"if [ -f locked ]; then echo 'ERROR: Could not connect to lockdownd: Password protected (-17)' >&2; exit 255; fi
case "$4" in ProductType) echo iPhone17,1 ;; ProductVersion) cat os ;; DeviceName) echo "Phone $2" ;; esac"#,
        );
        script(
            p,
            "ideviceinstaller",
            r#"test "$1" = -u && grep -q "$2" devices
case "$3" in
--xml) if test -f installed; then cat installed; else cat none; fi ;;
install)
    test -s "$4"; touch install_called
    echo "Installing 'com.example.demo'"
    if test -f reject; then echo 'ERROR: Install failed. Got error "ApplicationVerificationFailed" with code 0xe8008015: secret' >&2; exit 128; fi
    printf '\rInstall: InstallingApplication (60%%)'; sleep 0.3
    if test -f after; then cp after installed; fi ;;
*) exit 1 ;;
esac"#,
        );
        script(
            p,
            "ipatool",
            r#"echo "$*" >> calls
if test -f fail; then cat fail; exit 1; fi
case "$1" in
auth) echo '{"level":"info","name":"Sam","email":"sam@example.com","success":true}' ;;
search) echo '{"count":2,"apps":[{"id":17,"bundleID":"com.example.demo","name":"Demo","version":"4.0","price":0},{"id":0,"bundleID":"x","name":"Bad"}]}' ;;
list-versions) echo '{"externalVersionIdentifiers":["41","42","42","50"],"bundleID":"","success":true}' ;;
get-version-metadata)
    for a in "$@"; do if [ "${prev:-}" = --external-version-id ]; then ext=$a; fi; prev=$a; done
    v=$(grep "^$ext " history | cut -d' ' -f2)
    if [ -z "$v" ]; then echo '{"error":"invalid response","success":false}'; exit 1; fi
    echo "{\"externalVersionID\":\"$ext\",\"displayVersion\":\"$v\",\"releaseDate\":\"2024-05-06T00:00:00Z\",\"success\":true}" ;;
download)
    for a in "$@"; do test "$a" != --purchase || exit 10; last=$a; done
    if test -f slow; then cp fixture.ipa "$last.tmp"; exec sleep 30; fi
    cp fixture.ipa "$last" ;;
*) exit 1 ;;
esac"#,
        );
        script(p, "curl", r#"for a in "$@"; do last=$a; done; echo "$last" >> urls; cat lookup"#);
        fs::write(p.join("lookup"), r#"{"resultCount":0,"results":[]}"#).unwrap();
        fs::write(p.join("history"), "41 2.2\n42 2.3\n50 4.0\n").unwrap();
        let app = App { id: 17, name: "Demo".into(), bundle: "com.example.demo".into(), latest: "4.0".into() };
        let release = Release { external: 42, version: "2.3".into(), date: String::new() };
        let world = Self { dir, app, release, job: Job::default() };
        world.write("after", &format!("<plist version=\"1.0\"><array>{}</array></plist>", dict("2.3", "41")));
        world
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
    fn write(&self, name: &str, text: &str) {
        fs::write(self.path(name), text).unwrap();
    }
    fn installed(&self, version: &str, build: &str) {
        self.write("installed", &format!("<plist version=\"1.0\"><array>{}</array></plist>", dict(version, build)));
    }
    fn get(&self) -> Outcome<(PathBuf, Package)> {
        download(&self.app, &self.release, &self.path("a folder/下载"), &self.job)
    }
    fn device(&self) -> Device {
        devices(&self.job).unwrap().remove(0).1.unwrap()
    }
    fn approve(&self) -> Outcome<Approval> {
        prepare(&self.get()?.0, &self.device(), &self.job)
    }
    fn touched(&self) -> bool {
        self.path("install_called").exists()
    }
}

fn dict(version: &str, build: &str) -> String {
    let xml = info(version, build, "");
    let from = xml.find("<dict>").unwrap();
    xml[from..].replace("</plist>", "")
}

fn kind<T>(outcome: Outcome<T>) -> Kind {
    outcome.err().expect("should fail").kind
}

#[test]
fn downloads_and_installs_after_approval() {
    let w = World::new();
    let approval = w.approve().unwrap();
    assert!(!w.touched());
    assert_eq!(approval.change(), Change::Fresh);
    assert!(approval.package.licensed);
    assert_eq!(approval.install(&w.job).unwrap(), ("2.3".into(), "41".into()));
    // Asked for again, the file that is there is used.
    w.get().unwrap();
    let calls = fs::read_to_string(w.path("calls")).unwrap();
    assert_eq!(calls.lines().filter(|l| l.starts_with("download")).count(), 1);
}

#[test]
fn says_which_way_the_version_goes() {
    let w = World::new();
    for (version, build, change) in [
        ("4.0", "90", Change::Downgrade),
        ("2.10", "50", Change::Downgrade),
        ("2.2", "40", Change::Upgrade),
        ("2.3", "40", Change::Upgrade),
        ("2.x", "40", Change::Replace),
    ] {
        w.installed(version, build);
        assert_eq!(w.approve().unwrap().change(), change, "{version}");
    }
    w.installed("2.3", "41");
    assert_eq!(kind(w.approve()), Kind::AlreadyInstalled);
}

#[test]
fn anything_changed_needs_a_new_approval() {
    let w = World::new();
    let approval = w.approve().unwrap();
    w.installed("1.0", "1");
    assert_eq!(kind(approval.install(&w.job)), Kind::DeviceChanged);
    let approval = w.approve().unwrap();
    w.write("os", "17.2");
    assert_eq!(kind(approval.install(&w.job)), Kind::DeviceChanged);
    let approval = w.approve().unwrap();
    let file = w.get().unwrap().0;
    fs::OpenOptions::new().append(true).open(file).unwrap().write_all(b"changed").unwrap();
    assert!(approval.install(&w.job).is_err());
    assert!(!w.touched());
}

#[test]
fn devices_that_cannot_take_it() {
    let w = World::new();
    w.write("os", "15.7.9");
    assert_eq!(kind(w.approve()), Kind::OsTooOld);
    w.write("os", "17.1");
    let file = w.path("ipad.ipa");
    ipa(&file, IPAD_ONLY);
    assert_eq!(kind(prepare(&file, &w.device(), &w.job)), Kind::WrongFamily);
    assert!(!w.touched());
}

#[test]
fn tells_apart_no_device_locked_and_several() {
    let w = World::new();
    w.write("devices", "");
    assert_eq!(kind(devices(&w.job)), Kind::NoDevice);
    w.write("devices", "DDDDDDDD11\nDDDDDDDD22\n");
    let all = devices(&w.job).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].1.as_ref().unwrap().tail(), "DDDD22");
    w.write("locked", "");
    assert_eq!(kind(devices(&w.job).unwrap().remove(0).1), Kind::DeviceLocked);
}

#[test]
fn a_refused_or_unconfirmed_install_is_reported_once() {
    let w = World::new();
    w.write("reject", "");
    let failure = w.approve().unwrap().install(&w.job).unwrap_err();
    assert_eq!(failure, Failure::new(Kind::InstallRejected, "ApplicationVerificationFailed"));
    fs::remove_file(w.path("reject")).unwrap();
    fs::remove_file(w.path("after")).unwrap();
    assert_eq!(kind(w.approve().unwrap().install(&w.job)), Kind::Unconfirmed);
}

#[test]
fn a_wrong_download_is_not_kept() {
    let mut w = World::new();
    w.release.version = "2.4".into();
    assert_eq!(kind(w.get()), Kind::WrongPackage);
    w.release.version = "2.3".into();
    w.app.bundle = "com.example.other".into();
    assert_eq!(kind(w.get()), Kind::WrongPackage);
    assert_eq!(fs::read_dir(w.path("a folder/下载")).unwrap().count(), 0);
}

#[test]
fn a_stopped_download_ends_soon_and_leaves_nothing() {
    let w = World::new();
    w.write("slow", "");
    let (job, started) = (w.job.clone(), Instant::now());
    let stopper = thread::spawn(move || {
        while !matches!(job.stage(), Stage::Downloading(n) if n > 0) {
            assert!(started.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(20));
        }
        job.cancel();
    });
    assert_eq!(kind(w.get()), Kind::Cancelled);
    stopper.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!(fs::read_dir(w.path("a folder/下载")).unwrap().count(), 0);
}

#[test]
fn store_failures_keep_their_cause() {
    let w = World::new();
    for (raw, expected) in [
        (r#"{"error":"license is required","success":false}"#, Kind::LicenseRequired),
        (r#"{"error":"HTTP 503","success":false}"#, Kind::StoreBusy),
        (r#"{"error":"password token is expired","success":false}"#, Kind::NotSignedIn),
    ] {
        w.write("fail", raw);
        assert_eq!(kind(w.get()), expected);
        assert_eq!(kind(releases(17, &w.job)), expected);
    }
    w.write("fail", r#"{"error":"anything","success":false}"#);
    assert_eq!(kind(account(&w.job)), Kind::NotSignedIn);
}

#[test]
fn finds_apps_by_name_and_by_link() {
    let w = World::new();
    assert_eq!(account(&w.job).unwrap(), "Sam");
    assert_eq!(search("--purchase", "cn", &w.job).unwrap(), std::slice::from_ref(&w.app));
    assert!(fs::read_to_string(w.path("calls")).unwrap().contains("-- --purchase"));
    // An app without a page can still be chosen by its ID.
    let gone = search("333903271", "", &w.job).unwrap().remove(0);
    assert_eq!((gone.id, gone.bundle.as_str()), (333903271, ""));
    w.write(
        "lookup",
        r#"{"results":[{"trackId":333903271,"trackName":"X","bundleId":"com.atebits.Tweetie2","version":"12"}]}"#,
    );
    let found = search("https://apps.apple.com/jp/app/x/id333903271", "cn", &w.job).unwrap().remove(0);
    assert_eq!(found.bundle, "com.atebits.Tweetie2");
    let urls = fs::read_to_string(w.path("urls")).unwrap();
    assert!(urls.contains("country=us") && urls.contains("country=jp"));
}

#[test]
fn finds_a_version_without_asking_for_every_release() {
    let w = World::new();
    let ids: Vec<u64> = (1..=200).collect();
    // 30 is the same version again; 100, where the search starts, has no details.
    let history: String =
        ids.iter().filter(|i| **i != 100).map(|i| format!("{i} 1.{}\n", if *i == 31 { 30 } else { *i })).collect();
    w.write("history", &history);
    let mut catalog = Catalog::open(&w.path("cache"));
    let found = catalog.find(17, &ids, "1.30", &w.job).unwrap();
    assert_eq!(found.matches.iter().map(|r| r.external).collect::<Vec<_>>(), [31, 30]);
    assert!(!found.complete);
    let asked = |w: &World| fs::read_to_string(w.path("calls")).unwrap().lines().count();
    let before = asked(&w);
    assert!(before < 20, "{before}");
    // A version that is not there is not claimed to be missing for certain.
    let none = catalog.find(17, &ids, "9.9", &w.job).unwrap();
    assert!(none.matches.is_empty() && !none.complete);
    // Looking at every release settles it.
    catalog.read(17, &ids[..40], 5, &w.job).unwrap();
    catalog.read(17, &ids[..40], usize::MAX, &w.job).unwrap();
    assert!(catalog.find(17, &ids[..40], "9.9", &w.job).unwrap().complete);
    // What was learned is still known the next time.
    let before = asked(&w);
    let mut again = Catalog::open(&w.path("cache"));
    assert_eq!(again.find(17, &ids, "1.30", &w.job).unwrap().matches.len(), 2);
    assert!(asked(&w) - before <= 1);
}

#[test]
fn a_store_without_any_details_is_an_error_not_an_empty_list() {
    let w = World::new();
    w.write("history", "");
    let ids: Vec<u64> = (1..=60).collect();
    let mut catalog = Catalog::open(&w.path("cache"));
    assert_eq!(kind(catalog.read(17, &ids, usize::MAX, &w.job)), Kind::VersionUnavailable);
    assert_eq!(kind(catalog.find(17, &ids, "1.0", &w.job)), Kind::VersionUnavailable);
    assert!(fs::read_to_string(w.path("calls")).unwrap().lines().count() <= 10);
}

#[test]
fn lists_releases_highest_first() {
    let w = World::new();
    assert_eq!(releases(17, &w.job).unwrap(), [50, 42, 41]);
}

#[test]
fn the_sign_in_script_only_runs_the_bundled_tool() {
    let w = World::new();
    let file = sign_in_script(&w.path("scripts"), true).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("/ipatool' auth login\n") && !text.contains("--password"));
    assert_eq!(fs::metadata(file).unwrap().permissions().mode() & 0o777, 0o700);
}
