//! Why something stopped. The interface turns a kind into words and a next
//! step for the user; `detail` is only ever text that is safe to show.

pub type Outcome<T> = Result<T, Failure>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    // The store.
    NotSignedIn,
    LicenseRequired,
    RateLimited,
    StoreBusy,
    Network,
    AppNotFound,
    VersionUnavailable,
    StoreOther,
    // The package.
    FileMissing,
    NotAnIpa,
    WrongPackage,
    FileChanged,
    NotWritable,
    MacFull,
    // The device.
    NoDevice,
    SeveralDevices,
    DeviceLocked,
    DeviceUntrusted,
    DeviceChanged,
    OsTooOld,
    WrongFamily,
    AlreadyInstalled,
    DeviceFull,
    DowngradeRefused,
    InstallRejected,
    Unconfirmed,
    DeviceOther,
    // Everything else.
    ToolMissing,
    Timeout,
    Cancelled,
    BadInput,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Failure {
    pub kind: Kind,
    pub detail: String,
}

impl Failure {
    pub fn new(kind: Kind, detail: impl Into<String>) -> Self {
        Self { kind, detail: detail.into() }
    }
}

impl From<Kind> for Failure {
    fn from(kind: Kind) -> Self {
        Self::new(kind, "")
    }
}

/// Reads a tool's output for a known cause. The output itself may hold account
/// data, so nothing of it is kept but a device error's name.
pub(crate) fn classify(tool: &str, output: &[u8]) -> Failure {
    let text = String::from_utf8_lossy(output);
    let msg = text.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| msg.contains(w));
    if has(&["no space left"]) {
        return Kind::MacFull.into();
    }
    let kind = match tool {
        "ipatool" | "curl" => {
            if has(&["license is required"]) {
                Kind::LicenseRequired
            } else if has(&["429", "too many requests", "rate limit"]) {
                Kind::RateLimited
            } else if has(&["503", "502", "504", "service unavailable", "temporarily unavailable"]) {
                Kind::StoreBusy
            } else if has(&[
                "keychain",
                "password token is expired",
                "invalid credentials",
                "failed to get account",
                "not logged",
                "log in",
            ]) {
                Kind::NotSignedIn
            } else if has(&["app not found"]) {
                Kind::AppNotFound
            } else if tool == "curl"
                || has(&["no such host", "dial tcp", "i/o timeout", "connection re", "network is", "tls handshake"])
            {
                Kind::Network
            } else if has(&["invalid response", "info.plist", "display version", "release date"]) {
                Kind::VersionUnavailable
            } else {
                Kind::StoreOther
            }
        }
        _ => {
            if has(&["password protected", "passwordprotected"]) {
                Kind::DeviceLocked
            } else if has(&[
                "pairing dialog response pending",
                "user denied pairing",
                "invalid hostid",
                "pairing failed",
                "not paired",
            ]) {
                Kind::DeviceUntrusted
            } else if has(&["no device found", "not found!", "mux error"]) {
                Kind::NoDevice
            } else if has(&["downgrade"]) {
                Kind::DowngradeRefused
            } else if has(&["deviceosversiontoolow", "minimumosversion", "osversiontoolow"]) {
                Kind::OsTooOld
            } else if has(&["devicefamily", "device family", "devicenotsupported"]) {
                Kind::WrongFamily
            } else if has(&["not enough space", "insufficient", "nospace", "enospc", "disk full"]) {
                Kind::DeviceFull
            } else if msg.contains("got error") {
                Kind::InstallRejected
            } else {
                Kind::DeviceOther
            }
        }
    };
    Failure::new(kind, error_name(&text))
}

/// `ApplicationVerificationFailed` of `Got error "ApplicationVerificationFailed"`.
fn error_name(text: &str) -> String {
    text.split_once("Got error \"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(name, _)| name)
        .filter(|n| n.len() <= 80 && n.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_messages_become_kinds() {
        for (tool, raw, kind) in [
            ("ipatool", "license is required", Kind::LicenseRequired),
            ("ipatool", "anisette provisioning returned HTTP 503", Kind::StoreBusy),
            ("ipatool", "password token is expired", Kind::NotSignedIn),
            ("ipatool", "The specified item could not be found in the keychain", Kind::NotSignedIn),
            ("ipatool", "HTTP 429", Kind::RateLimited),
            ("ipatool", "dial tcp: lookup x: no such host", Kind::Network),
            ("ipatool", "something new", Kind::StoreOther),
            ("ideviceinfo", "Could not connect to lockdownd: Password protected (-17)", Kind::DeviceLocked),
            ("ideviceinfo", "Pairing dialog response pending (-19)", Kind::DeviceUntrusted),
            ("ideviceinfo", "ERROR: Device X not found!", Kind::NoDevice),
            ("ideviceinstaller", "Got error \"DeviceOSVersionTooLow\" with code", Kind::OsTooOld),
        ] {
            assert_eq!(classify(tool, raw.as_bytes()).kind, kind, "{raw}");
        }
    }

    #[test]
    fn only_a_plain_error_name_is_kept() {
        let raw =
            b"token=SECRET ERROR: Install failed. Got error \"ApplicationVerificationFailed\" with code 0xe8: SECRET";
        let failure = classify("ideviceinstaller", raw);
        assert_eq!(failure, Failure::new(Kind::InstallRejected, "ApplicationVerificationFailed"));
        assert_eq!(classify("ideviceinstaller", b"Got error \"a b/c\"").detail, "");
        assert_eq!(classify("ipatool", b"token=SECRET license is required").detail, "");
    }
}
