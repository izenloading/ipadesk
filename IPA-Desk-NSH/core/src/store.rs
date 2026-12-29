//! The App Store, by way of the bundled ipatool: the account, finding an app,
//! its past versions, and downloading one. Nothing here buys or claims an app.
use crate::{
    Failure, Job, Kind, Outcome, Package, Stage,
    failure::classify,
    process::{Tool, path},
    version,
};
use serde_json::{Value, json};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const JSON: [&str; 3] = ["--format", "json", "--non-interactive"];

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct App {
    pub id: u64,
    pub name: String,
    /// Empty when the store has no page for the app any more.
    pub bundle: String,
    pub latest: String,
}

/// One entry of an app's history. Several may show the same version.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Release {
    pub external: u64,
    pub version: String,
    pub date: String,
}

/// What a search for one version found.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Found {
    pub matches: Vec<Release>,
    /// Every release was looked at, so an empty `matches` means there is none.
    pub complete: bool,
}

/// What the user typed to find an app.
#[derive(Debug, Eq, PartialEq)]
enum Query {
    Id(u64, Option<String>),
    Term(String),
}

fn query(text: &str) -> Outcome<Query> {
    let text = text.trim();
    if text.is_empty() || text.len() > 400 || text.chars().any(char::is_control) {
        return Err(Kind::BadInput.into());
    }
    if let Ok(id) = text.parse::<u64>()
        && text.len() >= 6
    {
        return Ok(Query::Id(id, None));
    }
    let Some(rest) =
        text.strip_prefix("https://apps.apple.com/").or_else(|| text.strip_prefix("https://itunes.apple.com/"))
    else {
        return Ok(Query::Term(text.to_owned()));
    };
    let segments: Vec<_> = rest.split(['/', '?', '#']).collect();
    let id = segments.iter().find_map(|s| s.strip_prefix("id").and_then(|n| n.parse().ok())).ok_or(Kind::BadInput)?;
    Ok(Query::Id(id, segments.first().and_then(|s| country(s))))
}

fn country(s: &str) -> Option<String> {
    (s.len() == 2 && s.bytes().all(|b| b.is_ascii_alphabetic())).then(|| s.to_ascii_lowercase())
}

/// The last JSON line that has `key`.
fn record(raw: &[u8], key: &str) -> Outcome<Value> {
    raw.split(|b| *b == b'\n')
        .rev()
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
        .find(|v| v["success"] != false && !v[key].is_null())
        .ok_or_else(|| classify("ipatool", raw))
}

fn ipatool(args: &[&str], seconds: u64, job: &Job) -> Outcome<Vec<u8>> {
    // The options go first: what follows `--` is never read as one.
    let mut all: Vec<&str> = vec![args[0]];
    all.extend(JSON);
    all.extend(&args[1..]);
    Tool::new("ipatool", &all, seconds).run(job)
}

/// The signed-in account's name.
pub fn account(job: &Job) -> Outcome<String> {
    let raw = ipatool(&["auth", "info"], 90, job).map_err(|e| match e.kind {
        Kind::StoreOther => Kind::NotSignedIn.into(),
        _ => e,
    })?;
    let v = record(&raw, "email").map_err(|_| Kind::NotSignedIn)?;
    let name = v["name"].as_str().unwrap_or_default().trim();
    Ok(if name.is_empty() { v["email"].as_str().unwrap_or_default() } else { name }.to_owned())
}

/// Writes a script for Terminal that signs in with the bundled ipatool. The
/// password is typed there: it never passes through this app.
pub fn sign_in_script(dir: &Path, chinese: bool) -> Outcome<PathBuf> {
    let tool = path("ipatool")?;
    let tool = tool.to_str().ok_or(Kind::ToolMissing)?.replace('\'', r"'\''");
    let (intro, done) = if chinese {
        (
            "请输入 Apple 账号、密码和验证码。密码输入时不会显示。信息只交给 ipatool，IPA Desk 不会读取。",
            "完成后回到 IPA Desk，点「重新检查」。可以关闭这个窗口。",
        )
    } else {
        (
            "Enter your Apple Account, password and verification code. The password is not shown as you type. They go to ipatool only; IPA Desk does not read them.",
            "When done, go back to IPA Desk and choose Check Again. You can close this window.",
        )
    };
    fs::create_dir_all(dir).map_err(|_| Kind::NotWritable)?;
    let file = dir.join("sign-in.command");
    let body = format!("#!/bin/sh\nclear\necho '{intro}'\necho\n'{tool}' auth login\necho\necho '{done}'\n");
    fs::write(&file, body).map_err(|_| Kind::NotWritable)?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).map_err(|_| Kind::NotWritable)?;
    Ok(file)
}

/// Finds apps by name, App Store link or ID. `region` is a country code for
/// links and IDs that do not name one.
pub fn search(text: &str, region: &str, job: &Job) -> Outcome<Vec<App>> {
    let term = match query(text)? {
        Query::Id(id, from) => {
            let region = from.or_else(|| country(region)).unwrap_or_else(|| "us".into());
            return Ok(vec![lookup(id, &region, job)?]);
        }
        Query::Term(term) => term,
    };
    let raw = ipatool(&["search", "--limit", "20", "--platform", "iphone", "--", &term], 90, job)?;
    let v = record(&raw, "count")?;
    let apps: Vec<_> = v["apps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(App {
                id: a["id"].as_u64().filter(|id| *id > 0)?,
                name: a["name"].as_str()?.to_owned(),
                bundle: a["bundleID"].as_str()?.to_owned(),
                latest: a["version"].as_str().unwrap_or_default().to_owned(),
            })
        })
        .collect();
    if apps.is_empty() { Err(Kind::AppNotFound.into()) } else { Ok(apps) }
}

/// The store's public page data. An app that was taken down has none, but may
/// still be downloaded by its ID, so that is not an error.
fn lookup(id: u64, region: &str, job: &Job) -> Outcome<App> {
    let url = format!("https://itunes.apple.com/lookup?id={id}&entity=software&country={region}");
    let raw = Tool::new("curl", &["-fsS", "--proto", "=https", "-m", "25", &url], 30).run(job)?;
    let v: Value = serde_json::from_slice(&raw).map_err(|_| Kind::StoreOther)?;
    let found = v["results"].as_array().into_iter().flatten().find(|a| a["trackId"] == id);
    let text = |key: &str| found.and_then(|a| a[key].as_str()).unwrap_or_default().to_owned();
    let name = text("trackName");
    Ok(App {
        id,
        name: if name.is_empty() { format!("App {id}") } else { name },
        bundle: text("bundleId"),
        latest: text("version"),
    })
}

/// The external IDs of an app's releases, highest first. Higher usually means
/// newer, which the store does not promise.
pub fn releases(app: u64, job: &Job) -> Outcome<Vec<u64>> {
    let id = app.to_string();
    let raw = ipatool(&["list-versions", "--app-id", &id, "--platform", "iphone"], 120, job)?;
    let v = record(&raw, "externalVersionIdentifiers")?;
    let mut ids: Vec<u64> = v["externalVersionIdentifiers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_u64().or_else(|| x.as_str()?.parse().ok()))
        .collect();
    ids.sort_unstable_by(|a, b| b.cmp(a));
    ids.dedup();
    if ids.is_empty() { Err(Kind::AppNotFound.into()) } else { Ok(ids) }
}

/// Version details already asked for. An external ID always means the same
/// release, so they never expire. No account data is kept.
pub struct Catalog {
    file: PathBuf,
    known: BTreeMap<String, Release>,
    /// Releases the store has no details of; asked for again next launch.
    missing: BTreeSet<String>,
}

/// This many releases in a row without details is a problem with the store.
const MISSING_IN_A_ROW: usize = 5;

impl Catalog {
    pub fn open(dir: &Path) -> Self {
        let file = dir.join("versions.json");
        let known = fs::read(&file)
            .ok()
            .and_then(|raw| serde_json::from_slice::<BTreeMap<String, [String; 2]>>(&raw).ok())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(key, [version, date])| {
                let external = key.split_once(':')?.1.parse().ok()?;
                Some((key, Release { external, version, date }))
            })
            .collect();
        Self { file, known, missing: BTreeSet::new() }
    }

    pub fn known(&self, app: u64, external: u64) -> Option<&Release> {
        self.known.get(&format!("{app}:{external}"))
    }

    /// Keeps what was learned; a cache that cannot be written is only slower.
    fn save(&self) {
        let map: BTreeMap<_, _> = self.known.iter().map(|(k, r)| (k, json!([r.version, r.date]))).collect();
        let Some(dir) = self.file.parent() else { return };
        let _ = fs::create_dir_all(dir);
        if let Ok(mut file) = tempfile::NamedTempFile::new_in(dir)
            && serde_json::to_writer(&mut file, &map).is_ok()
            && file.flush().is_ok()
        {
            let _ = file.persist(&self.file);
        }
    }

    pub fn release(&mut self, app: u64, external: u64, job: &Job) -> Outcome<Release> {
        if let Some(known) = self.known(app, external) {
            return Ok(known.clone());
        }
        job.ask();
        let (id, ext) = (app.to_string(), external.to_string());
        let args = ["get-version-metadata", "--app-id", &id, "--external-version-id", &ext, "--platform", "iphone"];
        let found = parse_release(&ipatool(&args, 150, job)?, external)?;
        self.known.insert(format!("{app}:{external}"), found.clone());
        self.save();
        Ok(found)
    }

    /// Looks for `wanted` among `ids`. Releases are nearly in version order, so
    /// it closes in on the place first. What that misses, looking at every
    /// release finds: the caller asks for that when `complete` is false.
    pub fn find(&mut self, app: u64, ids: &[u64], wanted: &str, job: &Job) -> Outcome<Found> {
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        let (mut low, mut high) = (0, ids.len());
        let mut hit = None;
        while low < high && hit.is_none() {
            let middle = low + (high - low) / 2;
            // A release without details says nothing: ask the ones after it.
            let mut order = None;
            let mut at = middle;
            while at < high && order.is_none() {
                if at - middle == MISSING_IN_A_ROW {
                    return Err(Kind::VersionUnavailable.into());
                }
                order = self.maybe(app, ids[at], job)?.and_then(|r| version::compare(&r.version, wanted));
                at += 1;
            }
            match order {
                Some(Ordering::Equal) => hit = Some(at - 1),
                Some(Ordering::Less) => low = at,
                Some(Ordering::Greater) | None => high = middle,
            }
        }
        let place = hit.unwrap_or(low);
        // The same version is often there more than once, side by side.
        for id in &ids[place.saturating_sub(2)..(place + 3).min(ids.len())] {
            self.maybe(app, *id, job)?;
        }
        Ok(self.matches(app, &ids, wanted))
    }

    /// Asks for up to `count` more releases, in the order of `ids`.
    pub fn read(&mut self, app: u64, ids: &[u64], count: usize, job: &Job) -> Outcome<()> {
        let new: Vec<_> = ids.iter().copied().filter(|id| !self.settled(app, *id)).take(count).collect();
        let mut missed = 0;
        for id in new {
            missed = if self.maybe(app, id, job)?.is_some() { 0 } else { missed + 1 };
            if missed == MISSING_IN_A_ROW {
                return Err(Kind::VersionUnavailable.into());
            }
        }
        Ok(())
    }

    /// Whether everything there is to know about a release is known.
    pub fn settled(&self, app: u64, external: u64) -> bool {
        let key = format!("{app}:{external}");
        self.known.contains_key(&key) || self.missing.contains(&key)
    }

    /// The matches among what is known already.
    pub fn matches(&self, app: u64, ids: &[u64], wanted: &str) -> Found {
        let known = ids.iter().filter_map(|id| self.known(app, *id));
        let mut matches: Vec<_> = known.filter(|r| version::same(&r.version, wanted)).cloned().collect();
        matches.sort_by_key(|r| std::cmp::Reverse(r.external));
        Found { matches, complete: ids.iter().all(|id| self.settled(app, *id)) }
    }

    /// `None` for a release the store has no details of.
    fn maybe(&mut self, app: u64, external: u64, job: &Job) -> Outcome<Option<Release>> {
        if self.missing.contains(&format!("{app}:{external}")) {
            return Ok(None);
        }
        match self.release(app, external, job) {
            Ok(release) => Ok(Some(release)),
            Err(e) if e.kind == Kind::VersionUnavailable => {
                self.missing.insert(format!("{app}:{external}"));
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }
}

fn parse_release(raw: &[u8], external: u64) -> Outcome<Release> {
    let v = record(raw, "displayVersion")?;
    let id = &v["externalVersionID"];
    let id = id.as_u64().or_else(|| id.as_str()?.parse().ok());
    let version = v["displayVersion"].as_str().unwrap_or_default();
    if id != Some(external) || version.is_empty() || version.len() > 64 {
        return Err(Kind::VersionUnavailable.into());
    }
    let date = v["releaseDate"].as_str().and_then(|s| s.get(..10)).unwrap_or_default();
    Ok(Release { external, version: version.to_owned(), date: date.to_owned() })
}

fn file_name(app: &App, release: &Release) -> String {
    let clean = |s: &str| -> String {
        let s: String =
            s.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { ' ' } else { c }).take(60).collect();
        s.split_whitespace().collect::<Vec<_>>().join(" ").trim_start_matches(['.', ' ']).to_owned()
    };
    format!("{} {} ({}).ipa", clean(&app.name), clean(&release.version), release.external)
}

fn check(app: &App, release: &Release, package: &Package) -> Outcome<()> {
    let bundle_ok = app.bundle.is_empty() || app.bundle == package.bundle;
    if bundle_ok && version::same(&release.version, &package.version) {
        return Ok(());
    }
    Err(Failure::new(Kind::WrongPackage, format!("{} {}", package.bundle, package.version)))
}

fn cannot_write(e: std::io::Error) -> Failure {
    match e.kind() {
        std::io::ErrorKind::StorageFull => Kind::MacFull,
        _ => Kind::NotWritable,
    }
    .into()
}

/// Where a release is saved in `dir`.
pub fn destination(app: &App, release: &Release, dir: &Path) -> PathBuf {
    dir.join(file_name(app, release))
}

/// Downloads a release into `dir` and checks what is inside. A file already
/// there is used when it is the right one, and never replaced.
pub fn download(app: &App, release: &Release, dir: &Path, job: &Job) -> Outcome<(PathBuf, Package)> {
    let dest = destination(app, release, dir);
    if dest.try_exists().map_err(cannot_write)? {
        job.set(Stage::Verifying);
        let package = Package::read(&dest)?;
        check(app, release, &package)?;
        return Ok((dest, package));
    }
    fs::create_dir_all(dir).map_err(cannot_write)?;
    let stage = tempfile::Builder::new().prefix(".ipa-desk-").tempdir_in(dir).map_err(cannot_write)?;
    let partial = stage.path().join("download.ipa");
    let (id, ext) = (app.id.to_string(), release.external.to_string());
    let mut tool = Tool::new(
        "ipatool",
        &["download", "--app-id", &id, "--external-version-id", &ext, "--platform", "iphone"],
        3 * 3600,
    );
    tool.args.extend(JSON.map(OsStr::new));
    tool.args.extend([OsStr::new("--output"), partial.as_os_str()]);
    job.set(Stage::Downloading(0));
    tool.watch(job, |_| {
        let sizes = fs::read_dir(stage.path()).into_iter().flatten().flatten();
        let most = sizes.filter_map(|f| f.metadata().ok()).map(|m| m.len()).max();
        job.set(Stage::Downloading(most.unwrap_or(0)));
    })?;
    job.set(Stage::Verifying);
    let package = Package::read(&partial)?;
    check(app, release, &package)?;
    job.check()?;
    if fs::hard_link(&partial, &dest).is_err() {
        // A disk without hard links: copy, still never over another file.
        let mut to = fs::File::create_new(&dest).map_err(cannot_write)?;
        let mut from = fs::File::open(&partial).map_err(cannot_write)?;
        if let Err(e) = std::io::copy(&mut from, &mut to) {
            let _ = fs::remove_file(&dest);
            return Err(cannot_write(e));
        }
    }
    Ok((dest, package))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_names_links_and_ids() {
        assert_eq!(query(" 333903271 ").unwrap(), Query::Id(333903271, None));
        let link = "https://apps.apple.com/cn/app/x/id333903271?l=zh";
        assert_eq!(query(link).unwrap(), Query::Id(333903271, Some("cn".into())));
        assert_eq!(query("https://apps.apple.com/app/id333903271").unwrap(), Query::Id(333903271, None));
        assert_eq!(query("--purchase").unwrap(), Query::Term("--purchase".into()));
        assert_eq!(query("2048").unwrap(), Query::Term("2048".into()));
        assert!(query("https://apps.apple.com/cn/developer/x").is_err());
        assert!(query("  ").is_err());
    }

    #[test]
    fn a_release_must_be_the_one_asked_for() {
        let raw = br#"{"externalVersionID":"456","displayVersion":"2.3","releaseDate":"2024-05-06T01:00:00Z","success":true}"#;
        let found = parse_release(raw, 456).unwrap();
        assert_eq!((found.version.as_str(), found.date.as_str()), ("2.3", "2024-05-06"));
        assert!(parse_release(raw, 789).is_err());
        assert!(parse_release(b"{}", 456).is_err());
    }

    #[test]
    fn file_names_stay_in_the_folder() {
        let app = App { name: "../a/b: c".into(), ..App::default() };
        let release = Release { external: 9, version: "1.0/2".into(), date: String::new() };
        assert_eq!(file_name(&app, &release), "a b c 1.0 2 (9).ipa");
    }
}
