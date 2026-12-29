# 第三方组件 / Third-party components

源码仓库不含预编译工具。打包时，IPA Desk 会附带四个独立程序 `ipatool`、`idevice_id`、`ideviceinfo` 和 `ideviceinstaller`。下表列出这四个工具及构建时使用的主要库。源码中的 `scripts/build-tools.sh` 固定了 ipatool 的 Go 模块版本和八个源码包的 SHA-256。应用将收集到的许可证放在 `Contents/Resources/licenses`。表中尚未逐项列出 Rust 和 Go 依赖。

The source repository excludes prebuilt tools. Packaging adds four executables to IPA Desk, `ipatool`, `idevice_id`, `ideviceinfo` and `ideviceinstaller`. The table covers these tools and the main libraries used to build them. The source tree's `scripts/build-tools.sh` pins the ipatool Go module version and the SHA-256 digests of eight source archives. The app includes the collected licenses in `Contents/Resources/licenses`. Individual Rust and Go dependencies are outside the scope of this table.

| 组件 / Component | 版本 / Version | 许可证 / License |
| --- | --- | --- |
| [ipatool](https://github.com/majd/ipatool) | 2.8.3 | MIT |
| [ideviceinstaller](https://github.com/libimobiledevice/ideviceinstaller) | 1.2.0 | GPL-2.0-or-later |
| [libimobiledevice](https://github.com/libimobiledevice/libimobiledevice) · [idevice_id](https://github.com/libimobiledevice/libimobiledevice/blob/1.4.0/tools/idevice_id.c) · [ideviceinfo](https://github.com/libimobiledevice/libimobiledevice/blob/1.4.0/tools/ideviceinfo.c) | 1.4.0 | LGPL-2.1-or-later |
| [libimobiledevice-glue](https://github.com/libimobiledevice/libimobiledevice-glue) | 1.4.0 | LGPL-2.1-or-later |
| [libusbmuxd](https://github.com/libimobiledevice/libusbmuxd) | 2.1.1 | LGPL-2.1-or-later |
| [libplist](https://github.com/libimobiledevice/libplist) | 2.9.1 | LGPL-2.1-or-later |
| [libtatsu](https://github.com/libimobiledevice/libtatsu) | 1.2.0 | LGPL-2.1-or-later |
| [libzip](https://libzip.org) | 1.12.1 | BSD-3-Clause |
| [OpenSSL](https://www.openssl.org) | 3.5.10 | Apache-2.0 |

分发应用前，请核对实际打包的依赖及其版权和许可声明，并检查静态链接组件的许可兼容性和重新链接要求。请准备 GPL/LGPL 组件的对应源码和构建脚本。构建时下载的源码包保存在本地 `vendor/cache`，仓库的自动源码快照不包含这些文件。

Before distributing the app, review the dependencies included in the build, their copyright and license notices, and the license compatibility and relinking requirements for statically linked components. Prepare the corresponding sources and build scripts for the GPL/LGPL components. The downloaded source archives are kept locally in `vendor/cache` and are excluded from the repository's automatic source snapshots.
