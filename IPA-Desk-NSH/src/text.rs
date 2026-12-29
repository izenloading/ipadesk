//! What the app says, in Chinese and English, and what the user can do about
//! each thing the app cannot do itself.
use ipa_desk_core::{Change, Failure, Kind, Stage};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Lang {
    #[default]
    Chinese,
    English,
}

impl Lang {
    pub fn of_locale(tag: &str) -> Self {
        if tag.to_ascii_lowercase().starts_with("zh") { Self::Chinese } else { Self::English }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "zh" => Some(Self::Chinese),
            "en" => Some(Self::English),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        self.pick("zh", "en")
    }

    pub fn pick<T>(self, chinese: T, english: T) -> T {
        match self {
            Self::Chinese => chinese,
            Self::English => english,
        }
    }
}

/// A button next to a problem that takes the user to where it is solved.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fix {
    SignIn,
    StorePage,
    ShowFile,
    Configurator,
    ChooseFolder,
}

impl Fix {
    pub fn label(self, l: Lang) -> &'static str {
        match self {
            Self::SignIn => l.pick("打开终端登录", "Sign In with Terminal"),
            Self::StorePage => l.pick("打开 App Store 页面", "Open App Store Page"),
            Self::ShowFile => l.pick("在访达中显示 IPA", "Show IPA in Finder"),
            Self::Configurator => l.pick("获取 Apple Configurator", "Get Apple Configurator"),
            Self::ChooseFolder => l.pick("更换保存位置", "Choose Another Folder"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Advice {
    pub title: String,
    pub body: String,
    pub fixes: Vec<Fix>,
    pub retry: bool,
}

pub fn advice(failure: &Failure, l: Lang) -> Advice {
    let mut fixes = Vec::new();
    let mut retry = true;
    let (title, body) = match failure.kind {
        Kind::NotSignedIn => {
            fixes.push(Fix::SignIn);
            (
                l.pick("需要登录 Apple 账号", "Sign in to your Apple Account"),
                l.pick(
                    "点「打开终端登录」，在终端里输入账号、密码和验证码。完成后回到这里点「重新检查」。IPA Desk 不会接触你的密码。",
                    "Choose Sign In with Terminal and enter your account, password and verification code there. Then come back and choose Check Again. IPA Desk never sees your password.",
                ),
            )
        }
        Kind::LicenseRequired => {
            fixes.push(Fix::StorePage);
            (
                l.pick("这个账号还没有获取过该应用", "This account does not have the app yet"),
                l.pick(
                    "请在 iPhone 的 App Store 中，用同一个 Apple 账号获取或购买一次该应用，然后点「重新检查」。IPA Desk 不会替你获取或购买。",
                    "In the App Store on your iPhone, get or buy the app once with the same Apple Account, then choose Check Again. IPA Desk does not get or buy apps for you.",
                ),
            )
        }
        Kind::RateLimited => (
            l.pick("App Store 暂时限制了请求", "The App Store is limiting requests"),
            l.pick(
                "查询太频繁了。请等几分钟再继续，已查到的版本都已保留。",
                "Too many requests. Wait a few minutes and continue. Versions already found are kept.",
            ),
        ),
        Kind::StoreBusy => (
            l.pick("Apple 服务暂时不可用", "Apple's service is unavailable"),
            l.pick("这通常是临时问题，请稍后重试。", "This is usually temporary. Try again later."),
        ),
        Kind::Network => (
            l.pick("无法连接 App Store", "Cannot reach the App Store"),
            l.pick("请检查这台 Mac 的网络或代理设置，然后重试。", "Check this Mac's network or proxy settings, then try again."),
        ),
        Kind::AppNotFound => (
            l.pick("没有找到应用", "App not found"),
            l.pick(
                "请换个关键词，或在 App Store 中复制应用链接粘贴到搜索框。应用可能未在你的账号地区上架。",
                "Try another name, or paste the app's App Store link. The app may not be offered in your account's region.",
            ),
        ),
        Kind::VersionUnavailable => (
            l.pick("商店没有返回这些版本的信息", "The store has no details of these versions"),
            l.pick(
                "可以稍后重试，或在版本框里直接输入你知道的外部版本 ID。",
                "Try again later, or enter an external version ID you know in the version box.",
            ),
        ),
        Kind::StoreOther => (
            l.pick("App Store 没有完成这次请求", "The App Store did not complete the request"),
            l.pick(
                "请确认登录仍然有效、账号地区能使用该应用，然后重试。",
                "Make sure you are still signed in and the app is offered in your region, then try again.",
            ),
        ),
        Kind::FileMissing => (
            l.pick("无法打开 IPA 文件", "Cannot open the IPA file"),
            l.pick("文件可能被移动或删除，或没有读取权限。请重新选择。", "It may have been moved or deleted, or cannot be read. Choose it again."),
        ),
        Kind::NotAnIpa => {
            fixes.push(Fix::ShowFile);
            (
                l.pick("这不是完整的 IPA 安装包", "This is not a complete IPA"),
                l.pick("请在访达中删除它，再重新下载，或选择另一个文件。", "Delete it in Finder and download it again, or choose another file."),
            )
        }
        Kind::WrongPackage => (
            l.pick("下载的内容与所选版本不一致", "The download is not the chosen version"),
            l.pick("已停止，没有安装任何内容。请选择列表中的另一个条目。", "Stopped; nothing was installed. Choose another entry in the list."),
        ),
        Kind::FileChanged => (
            l.pick("IPA 文件在确认后被改动", "The IPA changed after you confirmed"),
            l.pick("已停止安装。请重新检查后再确认。", "Installation stopped. Check again before confirming."),
        ),
        Kind::NotWritable => {
            fixes.push(Fix::ChooseFolder);
            (
                l.pick("无法写入保存位置", "Cannot write to the folder"),
                l.pick(
                    "请换一个文件夹，或在「系统设置 › 隐私与安全性 › 文件和文件夹」中允许访问。",
                    "Choose another folder, or allow access in System Settings › Privacy & Security › Files and Folders.",
                ),
            )
        }
        Kind::MacFull => {
            fixes.push(Fix::ChooseFolder);
            (
                l.pick("这台 Mac 的空间不足", "This Mac is out of space"),
                l.pick("请清理磁盘，或把保存位置换到其他磁盘，然后重试。", "Free up space or choose a folder on another disk, then try again."),
            )
        }
        Kind::NoDevice => (
            l.pick("没有找到 iPhone", "No iPhone found"),
            l.pick(
                "请用数据线连接 iPhone 并解锁。如果手机询问是否信任这台电脑，请点「信任」。只能充电的线无法识别。",
                "Connect your iPhone with a cable and unlock it. If it asks, tap Trust. Charge-only cables do not work.",
            ),
        ),
        Kind::SeveralDevices => (
            l.pick("连接了多台设备", "Several devices are connected"),
            l.pick("请在「设备」中选一台，再继续。", "Choose one under Device, then continue."),
        ),
        Kind::DeviceLocked => (
            l.pick("iPhone 已锁定", "The iPhone is locked"),
            l.pick("请在手机上输入密码解锁，保持亮屏，然后重新检查。", "Unlock it with its passcode, keep the screen on, then check again."),
        ),
        Kind::DeviceUntrusted => (
            l.pick("iPhone 还没有信任这台 Mac", "The iPhone does not trust this Mac"),
            l.pick(
                "请解锁手机，在弹窗中点「信任」并输入密码。没有弹窗时，请拔下数据线重新连接。",
                "Unlock it, tap Trust and enter the passcode. If nothing appears, unplug the cable and connect it again.",
            ),
        ),
        Kind::DeviceChanged => (
            l.pick("设备或已装版本发生了变化", "The device or its installed version changed"),
            l.pick("已停止，没有安装。请重新检查后再确认。", "Stopped; nothing was installed. Check again before confirming."),
        ),
        Kind::OsTooOld => (
            l.pick("iPhone 的系统版本太低", "The iPhone's iOS is too old"),
            l.pick("请选择更早的应用版本，或先在手机上升级系统。", "Choose an earlier version of the app, or update iOS first."),
        ),
        Kind::WrongFamily => {
            retry = false;
            (
                l.pick("这个版本只支持 iPad", "This version is for iPad only"),
                l.pick("请选择另一个版本，或连接 iPad。", "Choose another version or connect an iPad."),
            )
        }
        Kind::AlreadyInstalled => {
            retry = false;
            (
                l.pick("手机上已经是这个版本", "This version is already installed"),
                l.pick("不需要安装。", "There is nothing to install."),
            )
        }
        Kind::DeviceFull => (
            l.pick("iPhone 的空间不足", "The iPhone is out of space"),
            l.pick("请在手机的「设置 › 通用 › iPhone 储存空间」中清理后重试。", "Free up space in Settings › General › iPhone Storage, then try again."),
        ),
        Kind::DowngradeRefused => (
            l.pick("手机不允许直接降级", "The iPhone refused the older version"),
            l.pick(
                "需要先在手机上删除当前版本再安装。删除会清除该应用的本地数据，请先备份。IPA Desk 不会替你删除。",
                "Delete the current version on the iPhone first. That erases the app's local data, so back it up. IPA Desk does not delete it for you.",
            ),
        ),
        Kind::InstallRejected => {
            fixes.extend([Fix::ShowFile, Fix::Configurator]);
            (
                l.pick("iPhone 拒绝了安装", "The iPhone refused the installation"),
                l.pick(
                    "请确认手机的 App Store 登录的是下载所用的账号。仍然失败时，可以用 Apple 官方的 Apple Configurator 安装这个 IPA 文件。",
                    "Make sure the App Store on the iPhone uses the account that downloaded the app. If it still fails, install this IPA with Apple's Apple Configurator.",
                ),
            )
        }
        Kind::Unconfirmed => (
            l.pick("已提交安装，但没能确认结果", "Installed, but the result is unconfirmed"),
            l.pick("请先在手机上查看该应用的版本，不要急着重复安装。", "Check the app's version on the iPhone before installing again."),
        ),
        Kind::DeviceOther => (
            l.pick("与 iPhone 的通信中断", "Lost contact with the iPhone"),
            l.pick("请保持手机解锁，重新插拔数据线后再检查。", "Keep the iPhone unlocked, reconnect the cable and check again."),
        ),
        Kind::ToolMissing => {
            retry = false;
            (
                l.pick("应用内置的组件缺失", "A built-in component is missing"),
                l.pick(
                    "请重新安装 IPA Desk。从源码运行时，请先执行 scripts/build-tools.sh。",
                    "Install IPA Desk again. When running from source, run scripts/build-tools.sh first.",
                ),
            )
        }
        Kind::Timeout => (
            l.pick("等待超时", "It took too long"),
            l.pick(
                "如果系统弹出了钥匙串访问窗口，请点「允许」。也请检查网络和数据线，然后重试。",
                "If macOS asked for keychain access, choose Allow. Also check the network and the cable, then try again.",
            ),
        ),
        Kind::Cancelled => (l.pick("已停止", "Stopped"), l.pick("没有安装任何内容。", "Nothing was installed.")),
        Kind::BadInput => {
            retry = false;
            (
                l.pick("请检查输入的内容", "Check what you entered"),
                l.pick("可以输入应用名称、App Store 链接或应用 ID。", "Enter an app name, an App Store link or an app ID."),
            )
        }
    };
    let mut body = body.to_owned();
    // The tool's own error name is worth having when asking someone for help.
    let shown = matches!(
        failure.kind,
        Kind::InstallRejected | Kind::OsTooOld | Kind::WrongPackage | Kind::ToolMissing | Kind::NotAnIpa
    );
    if shown && !failure.detail.is_empty() {
        body.push_str(&format!(" ({})", failure.detail));
    }
    Advice { title: title.to_owned(), body, fixes, retry }
}

pub fn change(change: Change, l: Lang) -> &'static str {
    match change {
        Change::Fresh => l.pick("全新安装", "New install"),
        Change::Upgrade => l.pick("升级", "Upgrade"),
        Change::Downgrade => l.pick("降级", "Downgrade"),
        Change::Replace => l.pick("覆盖安装", "Replace"),
    }
}

pub fn stage(stage: Stage, l: Lang) -> String {
    match stage {
        Stage::Working => l.pick("正在处理…", "Working…").into(),
        Stage::Metadata(n) => {
            l.pick(format!("正在读取版本信息，已查询 {n} 个"), format!("Reading version details, {n} so far"))
        }
        Stage::Downloading(bytes) => {
            let size = megabytes(bytes);
            l.pick(format!("正在下载，已完成 {size}"), format!("Downloading, {size} so far"))
        }
        Stage::Verifying => l.pick("正在核对安装包…", "Checking the package…").into(),
        Stage::CheckingDevice => l.pick("正在读取设备…", "Reading the device…").into(),
        Stage::Copying => l.pick("正在把安装包传到手机，请勿断开…", "Copying to the device. Keep it connected…").into(),
        Stage::Installing(None) => l.pick("手机正在安装，请勿断开…", "Installing. Keep it connected…").into(),
        Stage::Installing(Some(p)) => {
            l.pick(format!("手机正在安装 {p}%，请勿断开…"), format!("Installing {p}%. Keep it connected…"))
        }
        Stage::Confirming => l.pick("正在确认手机上的版本…", "Confirming the version on the device…").into(),
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}

pub fn elapsed(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Kind; 31] = [
        Kind::NotSignedIn,
        Kind::LicenseRequired,
        Kind::RateLimited,
        Kind::StoreBusy,
        Kind::Network,
        Kind::AppNotFound,
        Kind::VersionUnavailable,
        Kind::StoreOther,
        Kind::FileMissing,
        Kind::NotAnIpa,
        Kind::WrongPackage,
        Kind::FileChanged,
        Kind::NotWritable,
        Kind::MacFull,
        Kind::NoDevice,
        Kind::SeveralDevices,
        Kind::DeviceLocked,
        Kind::DeviceUntrusted,
        Kind::DeviceChanged,
        Kind::OsTooOld,
        Kind::WrongFamily,
        Kind::AlreadyInstalled,
        Kind::DeviceFull,
        Kind::DowngradeRefused,
        Kind::InstallRejected,
        Kind::Unconfirmed,
        Kind::DeviceOther,
        Kind::ToolMissing,
        Kind::Timeout,
        Kind::Cancelled,
        Kind::BadInput,
    ];

    #[test]
    fn every_problem_is_explained_in_both_languages() {
        let chinese = |s: &str| s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
        for kind in ALL {
            let zh = advice(&kind.into(), Lang::Chinese);
            let en = advice(&kind.into(), Lang::English);
            assert!(chinese(&zh.title) && chinese(&zh.body), "{kind:?}");
            assert!(!chinese(&en.title) && !chinese(&en.body) && !en.body.is_empty(), "{kind:?}");
            assert_eq!(zh.fixes, en.fixes);
        }
    }

    #[test]
    fn languages_follow_the_system() {
        assert_eq!(Lang::of_locale("zh-Hans-CN"), Lang::Chinese);
        assert_eq!(Lang::of_locale("en-US"), Lang::English);
        assert_eq!(Lang::from_code(Lang::English.code()), Some(Lang::English));
    }
}
