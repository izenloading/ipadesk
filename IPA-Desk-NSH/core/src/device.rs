//! iPhones and iPads on USB, by way of the bundled libimobiledevice tools:
//! what is connected, what is installed, and installing one package.
use crate::{
    Failure, Job, Kind, Outcome, Package, Stage,
    process::Tool,
    version::{self, compare},
};
use std::{
    cmp::Ordering,
    ffi::OsStr,
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Device {
    pub udid: String,
    pub name: String,
    pub model: String,
    pub os: String,
}

/// The version and build of an installed app.
pub type Installed = Option<(String, String)>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    Fresh,
    Upgrade,
    Downgrade,
    /// The two versions cannot be told apart or ordered.
    Replace,
}

/// Everything the user agreed to. Installing checks all of it again.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Approval {
    pub device: Device,
    pub package: Package,
    pub installed: Installed,
    file: PathBuf,
}

fn udids(raw: &[u8]) -> Vec<String> {
    let mut ids: Vec<String> = String::from_utf8_lossy(raw)
        .lines()
        .map(str::trim)
        .filter(|s| (8..=80).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
        .filter(|s| !s.starts_with('-'))
        .map(str::to_owned)
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// The connected devices. One that is locked or not trusted yet is there with
/// the reason, so the user can be told what to do on it.
pub fn devices(job: &Job) -> Outcome<Vec<(String, Outcome<Device>)>> {
    job.set(Stage::CheckingDevice);
    let ids = udids(&Tool::new("idevice_id", &["-l"], 15).run(job)?);
    if ids.is_empty() {
        return Err(Kind::NoDevice.into());
    }
    Ok(ids
        .into_iter()
        .map(|id| {
            let device = Device::read(&id, job);
            (id, device)
        })
        .collect())
}

impl Device {
    fn read(udid: &str, job: &Job) -> Outcome<Self> {
        let field = |key: &str| -> Outcome<String> {
            let raw = Tool::new("ideviceinfo", &["-u", udid, "-k", key], 20).run(job)?;
            let s = String::from_utf8_lossy(&raw).trim().to_owned();
            if s.is_empty() || s.len() > 256 || s.chars().any(char::is_control) {
                return Err(Kind::DeviceUntrusted.into());
            }
            Ok(s)
        };
        Ok(Self {
            udid: udid.to_owned(),
            model: field("ProductType")?,
            os: field("ProductVersion")?,
            name: field("DeviceName")?,
        })
    }

    /// The end of the identifier, enough to tell two devices apart.
    pub fn tail(&self) -> &str {
        &self.udid[self.udid.len() - 6..]
    }

    pub fn installed(&self, bundle: &str, job: &Job) -> Outcome<Installed> {
        let args = [
            "-u",
            &self.udid,
            "--xml",
            "-b",
            bundle,
            "-a",
            "CFBundleIdentifier",
            "-a",
            "CFBundleShortVersionString",
            "-a",
            "CFBundleVersion",
            "list",
        ];
        let raw = Tool::new("ideviceinstaller", &args, 45).run(job)?;
        let odd = || Failure::from(Kind::DeviceOther);
        let apps = plist::Value::from_reader_xml(Cursor::new(raw)).map_err(|_| odd())?;
        for app in apps.as_array().ok_or_else(odd)? {
            let app = app.as_dictionary().ok_or_else(odd)?;
            let text = |k: &str| app.get(k).and_then(|v| v.as_string()).map(str::to_owned);
            if text("CFBundleIdentifier").as_deref() == Some(bundle) {
                let build = text("CFBundleVersion").ok_or_else(odd)?;
                let version = text("CFBundleShortVersionString").unwrap_or_else(|| build.clone());
                return Ok(Some((version, build)));
            }
        }
        Ok(None)
    }
}

/// Checks that `file` can go on `device`, and freezes both for the user to
/// agree to. Installs nothing.
pub fn prepare(file: &Path, device: &Device, job: &Job) -> Outcome<Approval> {
    job.set(Stage::Verifying);
    let package = Package::read(file)?;
    job.set(Stage::CheckingDevice);
    let device = Device::read(&device.udid, job)?;
    if compare(&device.os, &package.minimum) != Some(Ordering::Less) {
        // An iPhone app also runs on an iPad, not the other way round.
        if !device.model.starts_with("iPad") && !package.families.is_empty() && !package.families.contains(&1) {
            return Err(Kind::WrongFamily.into());
        }
    } else {
        return Err(Failure::new(Kind::OsTooOld, format!("{} < {}", device.os, package.minimum)));
    }
    let installed = device.installed(&package.bundle, job)?;
    if installed.as_ref().is_some_and(|(v, b)| *v == package.version && *b == package.build) {
        return Err(Failure::new(Kind::AlreadyInstalled, &package.version));
    }
    job.check()?;
    Ok(Approval { device, package, installed, file: file.to_owned() })
}

/// The percentage the tool printed last: `Install: InstallingApplication (60%)`.
fn percent(out: &[u8]) -> Option<u8> {
    let text = String::from_utf8_lossy(&out[out.len().saturating_sub(200)..]).into_owned();
    let (before, _) = text.rsplit_once("%)")?;
    before.rsplit_once('(')?.1.parse().ok().filter(|p| *p <= 100)
}

impl Approval {
    pub fn change(&self) -> Change {
        let Some((version, build)) = &self.installed else { return Change::Fresh };
        let order = match version::compare(&self.package.version, version) {
            Some(Ordering::Equal) => version::compare(&self.package.build, build),
            order => order,
        };
        match order {
            Some(Ordering::Greater) => Change::Upgrade,
            Some(Ordering::Less) => Change::Downgrade,
            _ => Change::Replace,
        }
    }

    /// Installs once. Nothing is uninstalled or tried again, and once the
    /// device has the package neither time nor the user stops it: a tool
    /// killed half way would leave the device's state unknown.
    pub fn install(self, job: &Job) -> Outcome<(String, String)> {
        job.set(Stage::Verifying);
        let dir = tempfile::tempdir().map_err(|_| Kind::NotWritable)?;
        let file = dir.path().join("install.ipa");
        // The bytes that are checked are the bytes that are installed.
        fs::copy(&self.file, &file).map_err(|e| match e.kind() {
            std::io::ErrorKind::StorageFull => Kind::MacFull,
            _ => Kind::FileMissing,
        })?;
        if Package::read(&file)? != self.package {
            return Err(Kind::FileChanged.into());
        }
        job.set(Stage::CheckingDevice);
        let bundle = &self.package.bundle;
        let now = Device::read(&self.device.udid, job)?;
        if now != self.device || now.installed(bundle, job)? != self.installed {
            return Err(Kind::DeviceChanged.into());
        }
        job.check()?;
        job.set(Stage::Copying);
        let mut tool = Tool::new("ideviceinstaller", &["-u", &self.device.udid, "install"], 0);
        tool.args.push(OsStr::new(&file));
        tool.seconds = None;
        tool.watch(job, |out| {
            if out.windows(10).any(|w| w == b"Installing") {
                job.set(Stage::Installing(percent(out)));
            }
        })?;
        job.set(Stage::Confirming);
        // From here a stop request changes nothing: the app is on the device.
        let quiet = Job::default();
        let wanted = Some((self.package.version.clone(), self.package.build.clone()));
        for pause in [500, 1000, 2000, 3000] {
            thread::sleep(Duration::from_millis(pause));
            if self.device.installed(bundle, &quiet).is_ok_and(|found| found == wanted) {
                return Ok((self.package.version, self.package.build));
            }
        }
        Err(Kind::Unconfirmed.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_devices_once() {
        assert!(udids(b"").is_empty());
        assert_eq!(udids(b"AB123456\nFF888888\nAB123456\n"), ["AB123456", "FF888888"]);
        assert_eq!(udids(b"0000-D0000\nERROR: x\n--------x\n"), ["0000-D0000"]);
    }

    #[test]
    fn reads_the_last_percentage() {
        assert_eq!(percent(b"Install: A (5%)\rInstall: B (60%)"), Some(60));
        assert_eq!(percent(b"Copying 'x' to device... DONE.\n"), None);
    }
}
