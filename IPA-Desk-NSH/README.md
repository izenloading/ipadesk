# IPA Desk

[English](#english)

在 Mac 上为 iPhone 安装指定版本的应用。在同一个窗口里搜索应用、选择历史版本、下载、核对和安装。需要 macOS 14 或更高版本，支持 Apple 芯片和 Intel 芯片的 Mac。打包版内置商店和设备工具，查询商店链接或应用 ID 时使用系统 curl，无需安装 Homebrew。界面支持中文和英文，默认跟随系统，可在右上角切换。

## 使用

1. **选择应用**　输入名称、App Store 链接或应用 ID。商店操作需要登录时，请在终端中通过 ipatool 登录。已有 IPA 文件时，点「使用已有 IPA…」或把文件拖进窗口。读取本地文件无需登录。
2. **选择版本**　从列表中选择，或输入版本号（如 `12.31.1`）查找，也可以直接输入外部版本 ID。快速查找会列出已查到的匹配条目。若还有未查版本，可点「查完全部」。商店缺少元数据时，结果可能不完整。
3. **安装**　用数据线连接 iPhone，商店版本点「下载并安装」，本地文件点「安装」。核对设备、当前版本和目标构建后，点「确认安装」才会开始。覆盖或降级前请备份重要数据。

应用做不到的事会说明原因和操作方法，例如登录、在 App Store 获取应用、信任电脑、清理空间。处理后点「重新检查」继续。

应用不会自动获取或购买应用、卸载应用、重复安装，或替换已有的 IPA 文件。商店下载需要账号已获取该应用。同名文件通过版本及可用的 Bundle ID 检查后会被复用。同一显示版本可能对应多个构建，请留意确认页的构建号。旧版本能否运行和登录由该应用的开发者决定。

## 从源码构建

在包含 `Cargo.toml` 的 `IPA-Desk-NSH/` 目录执行以下命令。运行模拟测试需要 Xcode 命令行工具和 Rust 1.97 或更高版本，首次构建可能要联网获取依赖。编译内置工具还需要 Go、CMake 和 pkg-config。ipatool 2.8.3 的 `go.mod` 声明 Go 1.26.5。打包通用版前执行 `rustup target add aarch64-apple-darwin x86_64-apple-darwin`。

```sh
cargo test --workspace --locked     # 测试使用模拟工具，不访问真实账号、商店或设备
scripts/build-tools.sh              # 从固定版本的源码编译内置工具到 vendor/bin
cargo run --locked                  # 开发时运行
scripts/package.sh                  # 生成 dist/IPA Desk.app 和 zip
```

默认生成使用临时签名的本地测试包。准备 Developer ID 分发包时可用 `SIGN_IDENTITY="Developer ID Application: …" scripts/package.sh` 指定证书。脚本不执行 Apple 公证。

IPA Desk 自有源代码采用 [Apache License 2.0](../LICENSE.md)。应用打包时会加入独立的第三方工具，分发前请查阅[第三方组件声明](THIRD_PARTY_NOTICES.md)。

## 代码

| 位置 | 内容 |
| --- | --- |
| `core/src/store.rs` | 账号、搜索、历史版本、下载（ipatool 和系统 curl） |
| `core/src/device.rs` | 设备、安装前检查、安装和回读（libimobiledevice、ideviceinstaller） |
| `core/src/package.rs` | 读取和核对 IPA |
| `core/src/process.rs`、`core/src/failure.rs` | 运行工具、识别错误原因 |
| `src/state.rs` | 界面状态和任务 |
| `src/view.rs`、`src/text.rs` | 界面，中英文文案与操作提示 |
| `core/src/simulation.rs`、`tests/` | 用模拟工具测试完整流程 |

调试版可以用模拟工具运行并保存窗口截图。调试参数会触发实际的界面操作，请保留下面的模拟工具设置。示例把应用数据和模拟设备状态放在同一个临时目录。

```sh
(
  set -e
  cargo build --locked
  target_dir=$(cargo metadata --no-deps --locked --format-version 1 | plutil -extract target_directory raw -o - -)
  demo_dir=$(mktemp -d)
  printf '%s\n' DDDDDDDD11 > "$demo_dir/devices"
  HOME="$demo_dir" TMPDIR="$demo_dir" IPA_DESK_TOOLS="$PWD/tests/stand-ins" IPA_DESK_STATE="$demo_dir" \
    "$target_dir/debug/ipa-desk" \
    --lang zh --query demo --press search,app,release --snapshot "$demo_dir/window.png"
  printf '%s\n' "$demo_dir/window.png"
)
```

## English

Find an iPhone app, choose a past version, download it and review the installation in one window. IPA Desk runs on macOS 14 or later on Apple silicon and Intel Macs. The packaged app bundles the store and device tools and uses the system curl for App Store links and IDs. It runs without Homebrew. Switch between Chinese and English at the top right.

1. **Choose an app** by name, App Store link or ID. When a store operation requires sign-in, use ipatool in Terminal. To open a local IPA without signing in, choose Use an IPA File… or drop it on the window.
2. **Choose a version** in the list, or type one (such as `12.31.1`) or an external version ID. Quick search shows matches found so far. Choose Check All to query remaining entries. Results may be incomplete if the store omits metadata.
3. **Install.** Connect the iPhone with a cable. Choose Download & Install for a store version or Install for a local file. Back up important data before replacing an app. Check the device, current version and target build, then choose Install Now.

If you need to sign in, get an app or trust the Mac, follow the prompt and choose Check Again. IPA Desk does not purchase or uninstall apps, retry installations automatically or overwrite existing IPAs. Store downloads require an app your Apple Account already has. IPA Desk reuses a file at the destination if its version and any known bundle ID match. Different builds may share the same version, so check the build number before confirming.

Run the commands above from `IPA-Desk-NSH/`. With the Xcode command line tools and Rust 1.97 or later, run `cargo test --workspace --locked` to test with stand-ins. Packaging also uses Go (ipatool 2.8.3 declares Go 1.26.5), CMake and pkg-config. Run `rustup target add aarch64-apple-darwin x86_64-apple-darwin`, then `scripts/package.sh`. The default signature is for local use.

IPA Desk's own source code is licensed under the [Apache License 2.0](../LICENSE.md). Packaging adds separate third-party tools. Review the [third-party notices](THIRD_PARTY_NOTICES.md) before distributing the app.
