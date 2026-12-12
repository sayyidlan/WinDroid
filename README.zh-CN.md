<div align="center">
  <img src="assets/logo.svg" alt="DroidNest logo" width="128" height="128">
  <h1>DroidNest</h1>
  <p><strong>自带 Play 商店与 Root 的安卓桌面环境</strong><br>支持 Windows、Linux 和 macOS — 像 WSA，但自带 Play 商店和 Root。</p>
  <p>
    <a href="https://github.com/sayyidlan/DroidNest/releases"><img src="https://img.shields.io/github/v/release/sayyidlan/DroidNest?label=Release&style=flat-square" alt="Release"></a>
    <a href="https://github.com/sayyidlan/DroidNest/releases"><img src="https://img.shields.io/github/downloads/sayyidlan/DroidNest/total?style=flat-square" alt="Downloads"></a>
    <img src="https://img.shields.io/badge/Windows%20%C2%B7%20Linux%20%C2%B7%20macOS-0078D6?style=flat-square" alt="Windows · Linux · macOS">
    <img src="https://img.shields.io/badge/Android-14-3DDC84?style=flat-square" alt="Android 14">
    <img src="https://img.shields.io/badge/Rust-native-DEA584?style=flat-square" alt="Rust native">
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow?style=flat-square" alt="License: MIT"></a>
  </p>
  <p>
    <a href="https://droidnest.us.ci/">官网</a> ·
    <a href="https://github.com/sayyidlan/DroidNest/releases">下载</a> ·
    <a href="CHANGELOG.md">更新日志</a> ·
    <a href="https://discord.gg/Qmt93kEBf">Discord</a>
  </p>
  <p>
    <a href="README.md">English</a> · 简体中文
  </p>
</div>

DroidNest（原名 **WinDroid**，因不再仅限 Windows 而更名）可在 **Windows、Linux 和 macOS** 上运行 **自带 Google Play 商店与 Magisk Root 的 Android 14**。

整个客户端使用 Rust 原生编写，为单个可执行文件，无 Electron 或 WebView 开销。界面基于 `egui`/`eframe` 构建，提供 **暖阳**（浅色）/ **深夜**（深色）两套随时间自动切换的编辑风主题。

## 下载（v1.0.0）

前往 [GitHub Releases](https://github.com/sayyidlan/DroidNest/releases)（tag `v1.0.0`）下载对应平台安装包：

- **Windows（x86_64）**：[`DroidNest.exe`](https://github.com/sayyidlan/DroidNest/releases/download/v1.0.0/DroidNest.exe) + [`runtime.zip`](https://github.com/sayyidlan/DroidNest/releases/download/v1.0.0/runtime.zip)（约 1.36 GB 安卓运行时，也可首次启动后在应用内自动下载）
- **Linux（x86_64 / amd64）**：[`DroidNest_1.0.0_amd64.deb`](https://github.com/sayyidlan/DroidNest/releases/download/v1.0.0/DroidNest_1.0.0_amd64.deb)（Debian/Ubuntu）或 [`DroidNest-v1.0.0-linux-x86_64.tar.gz`](https://github.com/sayyidlan/DroidNest/releases/download/v1.0.0/DroidNest-v1.0.0-linux-x86_64.tar.gz)
- **macOS（Apple Silicon & Intel）**：
  - 通用包：[`DroidNest-1.0.0-macos-universal.zip`](https://github.com/sayyidlan/DroidNest/releases/download/v1.0.0/DroidNest-1.0.0-macos-universal.zip) / `.tar.gz`
  - Apple Silicon（`arm64`）：[`DroidNest-1.0.0-macos-arm64.zip`](https://github.com/sayyidlan/DroidNest/releases/download/v1.0.0/DroidNest-1.0.0-macos-arm64.zip) / `.tar.gz`
  - Intel（`x86_64`）：[`DroidNest-1.0.0-macos-x86_64.zip`](https://github.com/sayyidlan/DroidNest/releases/download/v1.0.0/DroidNest-1.0.0-macos-x86_64.zip) / `.tar.gz`

## 安装

### Windows

**一行命令安装** — 粘贴到 PowerShell 中运行：

```powershell
irm https://droidnest.us.ci/install.ps1 | iex
```

**手动安装**：若曾安装过 ApkStart 请先卸载（存在冲突）；将 `runtime.zip` 放到 `DroidNest.exe` 同级目录（也可跳过此步，让应用在首次启动时自动下载），然后运行 `DroidNest.exe`。

### Linux

**Debian / Ubuntu（`.deb`）**：

```sh
sudo apt install ./DroidNest_1.0.0_amd64.deb
```

**便携压缩包（`.tar.gz`）**：

```sh
tar -xzf DroidNest-v1.0.0-linux-x86_64.tar.gz
cd DroidNest-linux-x86_64 && ./install.sh   # 或直接运行 ./DroidNest
```

系统要求：
- KVM：具备 `/dev/kvm` 的读写权限（`sudo usermod -aG kvm $USER`，完成后重新登录）。
- OpenSSL 3 与 X11/Wayland + GL 桌面环境（Debian/Ubuntu 依赖：`libssl3 libgl1 libegl1 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libx11-6`）。

由于 Windows 版 `runtime.zip` 无法在 Linux 上运行，首次启动时应用会自动从 Google 官方源下载模拟器、`platform-tools` 与 Android 14 Play 系统镜像（约 1.9 GB，支持断点续传、大小与 SHA-256 校验），并在可执行文件旁组装为 `runtime/` 目录。配置与安卓数据存放于 `~/.config/droidnest`。

### macOS

解压上述任意预编译归档（`universal`、`arm64` 或 `x86_64`），也可通过 `scripts/build-macos.sh` 从源码构建（签名相关说明见 `docs-macos-build.md`）。

- 首次启动时的运行时下载流程与 Linux 相同（分别对应 Apple Silicon `arm64` 或 Intel `x86_64` 镜像）。
- 配置与安卓数据存放于 `~/Library/Application Support/DroidNest`。
- 未签名构建首次启动需**右键 → 打开**以通过 Gatekeeper 验证。

## 功能特性

- **Rust 原生客户端**：单个原生可执行文件，启动快，无 Electron 与 WebView 负担。
- **默认自带 Play 商店**：开箱即用的 Android 14 Google Play 镜像，可在「实验室」一键切换回纯 AOSP 环境。
- **一键 Magisk Root**：自动修补 ramdisk，开关可逆。
- **应用管理**：展示真实应用名与主端从 APK 解析提取的应用图标（支持自适应图标合成），过滤输入法包，支持搜索、拖拽安装 APK（`adb install -r -t`），并自动将 Lawnchair 设为默认桌面。
- **原生断点续传部署**：内置 HTTP 下载、精确大小与 SHA-256 校验、`.zip` 解包以及 `.zst`/`.xz`/`.gz` 镜像展开，并校验 ext4 魔数（`0xEF53`）与自动检测修复损坏状态。
- **图形与硬件支持**：GPU 加速（`host → angle_indirect → swangle → software`）结合 `SurfaceFlinger` 实际渲染器检测与自动回退，支持摄像头与音频、双向共享文件夹（`DroidNestShared`）及全屏（`F11`）。
- **界面与多语言**：暖阳 / 深夜双主题按本地时间自动切换，提供首次启动引导、内置 12 节详细使用手册，支持 15 种界面语言以及完整 RTL 布局与阿拉伯语连字塑形。

## 运行时发现与旧版迁移

DroidNest 复用旧版 Electron 构建的运行时目录布局与安卓数据目录，老用户升级后可保留已安装应用、配置与共享文件（更名后的首次开机为冷启动，会清理旧快照）：

- **同目录优先**：将 `runtime.zip` 或已解压的 `runtime/`（或 `resources/runtime/`）置于可执行文件同级目录即可优先识别，压缩包与压缩镜像会自动解包展开。
- **Windows 回退查找顺序**：Electron 版 `settings.json`（`runtime.dir`）→ 同级 `DroidNest*` 文件夹下的 `resources\runtime` → `%APPDATA%\DroidNest\runtime`。
- **数据与配置路径（Windows）**：
  - 共享 AVD：`%APPDATA%\DroidNest\avd\droidnest.avd`
  - 原生配置：`%APPDATA%\DroidNest\rust-settings.json`
  - 模拟器日志：`%APPDATA%\DroidNest\emulator.log`

## 已知限制与路线图

- **已知限制**：`v1.0.0` 暂不支持单应用独立窗口，所有应用均在安卓桌面窗口内打开。
- **文字塑形限制**：在 `egui` 中，孟加拉语与天城文（印地语）暂不应用 GSUB 连字塑形（文本可读，会显示 halant 符号）。
- **路线图**：单应用独立窗口（窗口嵌入 / 独立窗口化）。

各版本详细改动（`v0.7.0` – `v1.0.0`）请参阅 [CHANGELOG.md](CHANGELOG.md)。

## 从源码构建

需要稳定版 Rust（`rustup`）。由于 `xz2` 依赖会从内嵌 C 源码编译 `liblzma`，目标平台的 C 编译器需位于 `PATH` 中。

**Windows**（在 Linux 下通过 `mingw-w64` / `llvm-mingw` 交叉编译）：

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
# -> target/x86_64-pc-windows-gnu/release/DroidNest.exe
```

**Linux**：

```sh
scripts/build-linux.sh
# -> dist/DroidNest-v1.0.0-linux-x86_64.tar.gz
```

**macOS**（在 Mac 上构建，签名请参考 `docs-macos-build.md`）：

```sh
scripts/build-macos.sh
```

**运行测试**：

```sh
cargo test
```

## 仓库目录结构

- `src/main.rs` — `egui` 界面（侧边栏、应用网格、主题、引导流程、使用手册）与应用状态机
- `src/platform.rs` — 各操作系统路径、可执行文件名、时钟与文件管理器集成
- `src/runtime.rs` — 运行时发现与部署（含 Linux/macOS 的 Google 组件）、AVD 与 `config.ini`
- `src/download.rs` — 原生断点续传 HTTP 下载与大小/SHA-256 校验
- `src/emulator.rs` — 模拟器参数/环境变量、进程启动、启动等待与 GPU 回退
- `src/adb.rs` — `adb` 封装（应用列表、启动、安装、渲染器检测、字体缩放、`acore` 自动修复）
- `src/apkicon.rs` — 主端 APK 二进制 `AndroidManifest.xml` / `resources.arsc` 解析与自适应图标合成
- `src/lab.rs` — 实验室功能（Google Play/AOSP 切换、Magisk 修补、共享文件夹、音视频/相机/驱动选项）
- `src/i18n.rs`、`src/i18n/` — 多语言文案、精选应用名映射与多语言使用手册
- `src/rtl.rs` — 阿拉伯语呈现形式连字塑形与双向文本重排
- `src/winfix.rs` — Win32 取消置顶与窗口边界巡检（其他平台为空操作）
- `src/procutil.rs` — 无控制台隐藏启动、进程树清理与退出兜底清理
- `src/userdata.rs` — 最小化 ext4 `userdata` 种子构建
- `src/settings.rs` — 原生配置读写及旧版 Electron `settings.json` 迁移
- `src/applog.rs`、`src/assets_b64.rs` — 应用日志与内嵌资源辅助模块
- `assets/` — 徽标、窗口图标、内置子集字体及 Cormorant Garamond 字体

## 许可证

[MIT](LICENSE)。基于 WinDroid Electron 版构建（其本身 fork 自 RoutineMiku 的 ApkStart，MIT 协议）。与 Microsoft 或 Google 无关联。
