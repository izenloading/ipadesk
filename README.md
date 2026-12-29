# IPA Desk

在 Mac 上查找 iPhone 应用的历史版本，下载自己有权使用的 IPA，或直接打开本地 IPA。安装前可以核对目标设备、当前版本和目标构建。在常规界面流程中，点击“确认安装”后才会向所选设备提交安装。

支持 macOS 14 及以上版本，提供中文和英文界面。仓库里的 Rust 工程位于 [IPA-Desk-NSH/](IPA-Desk-NSH/)。

[使用与构建](IPA-Desk-NSH/README.md) · [English guide](IPA-Desk-NSH/README.md#english) · [第三方组件](IPA-Desk-NSH/THIRD_PARTY_NOTICES.md)

## 先跑一次模拟流程

在 Mac 上安装 Xcode 命令行工具和 Rust 1.97 或更新版本。克隆仓库后，进入 Rust 工程运行测试。

```sh
git clone https://github.com/izenloading/ipadesk.git
cd ipadesk/IPA-Desk-NSH
cargo test --workspace --locked
```

首次运行 Cargo 可能需要下载依赖。默认测试会生成临时 IPA，使用模拟商店、设备和安装工具，无需 Apple 账号、已连接的手机或预编译的 `vendor/`。要查看完整的窗口交互示例，可以从 [tests/desktop.rs](IPA-Desk-NSH/tests/desktop.rs) 中的 `finds_downloads_and_installs_only_when_confirmed` 读起。

## 自动验证 macOS 发布包

[Verify macOS release](https://github.com/izenloading/ipadesk/actions/workflows/verify-macos.yml) 会在 `main` 上的工程、构建工作流或许可证变更时运行。推送 `v` 开头的标签也会触发构建，标签必须与应用版本一致，例如 `v0.2.0`。

默认使用 Intel Mac。有写入权限的维护者可以在工作流页面选择 **Run workflow** 手动运行。若排队时间过长，可在 **Build host** 中切换到 Apple 芯片的 Mac。两种构建机都会验证通用版。

[工作流](.github/workflows/verify-macos.yml) 在临时 Mac 上运行格式检查、Clippy 和模拟测试，生成临时签名的通用版 ZIP。解压后会核对版本、签名、许可文件，以及主程序和四个辅助工具的 arm64 与 x86_64 架构。验证结束后只保留运行日志和摘要，不上传应用包，也不创建 GitHub Release。

## 一次安装经过哪些步骤

```mermaid
flowchart TD
    search["搜索名称、链接或 App ID"] --> version["选择版本和外部版本 ID"]
    version -->|仅下载| save["下载或复用文件，核对后结束"]
    version -->|下载并安装| dev["选定 USB 设备"]
    dev --> download["下载或复用文件并核对"]
    local["选择或拖入 IPA 并读包"] -->|安装| pick["选定 USB 设备"]
    download --> prepare["读包并核对设备、系统版本和已装构建"]
    pick --> prepare
    prepare --> approve["展示安装前检查结果"]
    approve -->|用户确认| check["复制 IPA 并重新核对文件和设备"]
    check -->|一致| install["向指定 UDID 提交一次安装"]
    check -->|有变化| stop["中止并要求重新检查"]
    install --> readback["回读显示版本和构建号"]
```

窗口用 `Target::Release` 和 `Target::File` 区分两条入口。前者在选择“下载并安装”后先确定设备，再取得文件。后者可以直接读包。两条路径都经过 `prepare`，得到待确认的 `Approval`。切换应用、版本条目或设备会清除原有确认。

安装工具退出成功后，程序最多再查询四次。只有设备上的版本与构建号都匹配才显示成功。无法核实时会提示用户先检查手机。失败后点击“重新检查”会回到检查步骤，安装仍需再次确认。

## 代码导览

| 想了解的行为 | 建议从这里读起 |
| --- | --- |
| 如何创建窗口、处理退出 | [main.rs](IPA-Desk-NSH/src/main.rs) 启动 NSH macOS 后端，[lib.rs](IPA-Desk-NSH/src/lib.rs) 注册根组件与关闭事件 |
| 点击按钮后运行什么 | [view.rs](IPA-Desk-NSH/src/view.rs) 把交互映射到任务，[state.rs](IPA-Desk-NSH/src/state.rs) 的 `Ui::start` 分发任务，`Ui::run` 串行调度后台工作并更新界面 |
| 账号、搜索和历史版本 | [store.rs](IPA-Desk-NSH/core/src/store.rs) 按名称调用 ipatool，按链接或 ID 调用系统 curl 查询商店页面。`Catalog` 负责分批查询、匹配及缓存 |
| 如何识别 IPA | [package.rs](IPA-Desk-NSH/core/src/package.rs) 读取主应用元数据并计算文件摘要，[version.rs](IPA-Desk-NSH/core/src/version.rs) 按数字分段比较版本 |
| 何时会写入手机 | [device.rs](IPA-Desk-NSH/core/src/device.rs) 的 `devices` 枚举 USB 设备，`prepare` 只检查，`Approval::install` 复核并提交安装 |
| 进度、停止与报错 | [process.rs](IPA-Desk-NSH/core/src/process.rs) 启动子进程并限制输出，[job.rs](IPA-Desk-NSH/core/src/job.rs) 记录阶段和取消请求，[failure.rs](IPA-Desk-NSH/core/src/failure.rs) 与 [text.rs](IPA-Desk-NSH/src/text.rs) 把失败原因转成双语提示 |
| 怎样复现异常 | [simulation.rs](IPA-Desk-NSH/core/src/simulation.rs) 测核心流程，[tests/stand-ins/](IPA-Desk-NSH/tests/stand-ins/) 提供无窗口交互测试所用的模拟命令 |
| 怎样生成应用包 | [build-tools.sh](IPA-Desk-NSH/scripts/build-tools.sh) 构建四个工具，[package.sh](IPA-Desk-NSH/scripts/package.sh) 合并两种架构、复制资源、签名并压缩 |

## 核对结果能说明什么

- **版本查找**会先查询最可能匹配的条目及其附近版本。可以继续按每批 10 个或“查完全部”查询。多个外部 ID 可以共享同一显示版本，商店也可能缺少部分元数据。
- **包核对**会检查显示版本，以及商店能提供的 Bundle ID。复用同名文件时，仅凭这些信息无法确定它属于某个具体外部版本 ID。请核对确认页的应用名和构建号。
- **文件摘要**用于发现检查后发生的文件变化。`.sinf` 文件的存在只表明包内有相应条目。签名和授权是否可用由设备判断。旧版本能否打开、读取数据和登录需要另行验证。
- **安装操作**不会代购、自动卸载或自动重新提交。覆盖或降级前请备份重要数据。提交后请保持连接并等待回读。

## 本地数据

默认下载目录是 `~/Downloads/IPA Desk/`，可在界面里修改。桌面应用通过 NSH 保存语言和目录偏好，在应用数据目录中用 `versions.json` 缓存应用 ID、外部版本 ID、显示版本和日期。macOS 下该目录通常是 `~/Library/Application Support/cn.xaya.ipadesk/`。登录时生成的 `sign-in.command` 在终端调用 ipatool。密码和验证码由用户直接输入给该工具。

反馈问题时请使用模拟数据，并遮盖账号信息、设备名称、设备标识和本地路径。请勿附上真实 IPA、登录输出或签名材料。

## 维护与许可

维护者为 [izenloading](https://github.com/izenloading)。IPA Desk 自有源代码采用 [Apache License 2.0](LICENSE.md)。第三方组件保留各自的许可证，详见[第三方组件声明](IPA-Desk-NSH/THIRD_PARTY_NOTICES.md)。
