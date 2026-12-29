use crate::{Failure, Kind, Outcome};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};
use zip::ZipArchive;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Package {
    pub name: String,
    pub bundle: String,
    pub version: String,
    pub build: String,
    pub minimum: String,
    /// `UIDeviceFamily`: 1 is iPhone, 2 is iPad. Empty when not stated.
    pub families: Vec<u64>,
    /// Whether it carries the store's license data (`SC_Info/*.sinf`).
    pub licensed: bool,
    pub sha256: String,
}

fn main_plist(name: &str) -> bool {
    let mut parts = name.split('/');
    parts.next() == Some("Payload")
        && parts.next().is_some_and(|s| s.len() > 4 && s.ends_with(".app") && !s.contains('\\'))
        && parts.next() == Some("Info.plist")
        && parts.next().is_none()
}

/// `Payload/X.app/SC_Info/X.sinf`, of the main app only.
fn license(name: &str) -> bool {
    let parts: Vec<_> = name.split('/').collect();
    matches!(parts.as_slice(), ["Payload", app, "SC_Info", file]
        if app.ends_with(".app") && file.ends_with(".sinf"))
}

fn digest(mut file: &File) -> Outcome<String> {
    let mut sha = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|_| Kind::FileMissing)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(format!("{:x}", sha.finalize()))
}

fn invalid(why: &str) -> Failure {
    Failure::new(Kind::NotAnIpa, why)
}

impl Package {
    /// Reads the main app's Info.plist. Nothing is unpacked or run, and the
    /// file's name says nothing about its version.
    pub fn read(path: &Path) -> Outcome<Self> {
        let file = File::open(path).map_err(|_| Kind::FileMissing)?;
        if !file.metadata().is_ok_and(|m| m.is_file()) {
            return Err(Kind::FileMissing.into());
        }
        let sha256 = digest(&file)?;
        let mut zip = ZipArchive::new(file).map_err(|_| invalid("ZIP"))?;
        if zip.len() > 150_000 {
            return Err(invalid("ZIP"));
        }
        let key = {
            let mut entries = zip.file_names().filter(|s| main_plist(s));
            let key = entries.next().ok_or_else(|| invalid("Info.plist"))?.to_owned();
            if entries.next().is_some() {
                return Err(invalid("Payload"));
            }
            key
        };
        let licensed = zip.file_names().any(license);
        const MAX: u64 = 4 * 1024 * 1024;
        let mut raw = Vec::new();
        zip.by_name(&key)
            .map_err(|_| invalid("Info.plist"))?
            .take(MAX + 1)
            .read_to_end(&mut raw)
            .map_err(|_| invalid("Info.plist"))?;
        if raw.len() as u64 > MAX {
            return Err(invalid("Info.plist"));
        }
        let info = plist::Value::from_reader(Cursor::new(raw)).map_err(|_| invalid("Info.plist"))?;
        let d = info.as_dictionary().ok_or_else(|| invalid("Info.plist"))?;
        let text = |k: &str| {
            d.get(k)
                .and_then(|v| v.as_string())
                .filter(|v| !v.is_empty() && v.len() < 256 && !v.chars().any(char::is_control))
                .map(str::to_owned)
        };
        let field = |k: &str| text(k).ok_or_else(|| invalid(k));
        let bundle = field("CFBundleIdentifier")?;
        if !bundle_id(&bundle) {
            return Err(invalid("CFBundleIdentifier"));
        }
        Ok(Self {
            name: text("CFBundleDisplayName").or_else(|| text("CFBundleName")).unwrap_or_else(|| bundle.clone()),
            bundle,
            version: field("CFBundleShortVersionString")?,
            build: field("CFBundleVersion")?,
            minimum: field("MinimumOSVersion")?,
            families: d
                .get("UIDeviceFamily")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_unsigned_integer()).collect())
                .unwrap_or_default(),
            licensed,
            sha256,
        })
    }
}

pub(crate) fn bundle_id(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('-') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn ignores_nested_frameworks() {
        assert!(main_plist("Payload/X.app/Info.plist"));
        assert!(!main_plist("Payload/X.app/PlugIns/widget.appex/Info.plist"));
        assert!(!main_plist("Payload/X.app/Watch/Watch.app/Info.plist"));
        assert!(!main_plist("Payload/../Info.plist"));
        assert!(license("Payload/X.app/SC_Info/X.sinf"));
        assert!(!license("Payload/X.app/PlugIns/W.appex/SC_Info/W.sinf"));
    }
    #[test]
    fn reads_synthetic_binary_plist() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("demo.ipa");
        let mut zip = zip::ZipWriter::new(File::create(&file).unwrap());
        zip.start_file("Payload/D.app/Info.plist", zip::write::SimpleFileOptions::default()).unwrap();
        let mut dict = plist::Dictionary::new();
        for (k, v) in [
            ("CFBundleIdentifier", "com.test.D"),
            ("CFBundleShortVersionString", "2.3"),
            ("MinimumOSVersion", "16.2"),
            ("CFBundleVersion", "91"),
        ] {
            dict.insert(k.to_owned(), plist::Value::String(v.into()));
        }
        let mut plist = Vec::new();
        plist::Value::Dictionary(dict).to_writer_binary(&mut plist).unwrap();
        zip.write_all(&plist).unwrap();
        zip.finish().unwrap();
        let p = Package::read(&file).unwrap();
        assert_eq!(p.bundle, "com.test.D");
        assert_eq!(p.version, "2.3");
        assert_eq!(p.sha256.len(), 64);
        assert!(!p.licensed);
    }
}
