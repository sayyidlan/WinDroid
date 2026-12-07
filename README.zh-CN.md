<div align="center">
  <img src="assets/logo.svg" alt="WinDroid logo" width="128" height="128">
  <h1>WinDroid</h1>
  <p><strong>Windows 上的安卓子系统</strong><br>像 WSA 一样——但带 Play 商店和 root。</p>
  <p>
    <a href="https://github.com/sayyidlan/WinDroid/releases"><img src="https://img.shields.io/github/v/release/sayyidlan/WinDroid?label=Release&style=flat-square" alt="Release"></a>
    <a href="https://github.com/sayyidlan/WinDroid/releases"><img src="https://img.shields.io/github/downloads/sayyidlan/WinDroid/total?style=flat-square" alt="Downloads"></a>
    <img src="https://img.shields.io/badge/Windows-10%20%C2%B7%2011%20%C2%B7%20x64-0078D6?style=flat-square" alt="Windows 10 · 11 · x64">
    <img src="https://img.shields.io/badge/Android-14-3DDC84?style=flat-square" alt="Android 14">
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow?style=flat-square" alt="License: MIT"></a>
  </p>
  <p>
    <a href="https://windroid.us.ci/">官网</a> ·
    <a href="https://github.com/sayyidlan/WinDroid/releases">下载</a> ·
    <a href="https://discord.gg/Qmt93kEBf">Discord</a> ·
    <a href="README.md">English</a>
  </p>
</div>

在 Windows 桌面上运行安卓应用，自带 Google Play、GPU 加速和 root。微软把 WSA 砍了，这是它的替代品，而且能做到 WSA 从没做到的事。

**当前版本：v0.6.18**（2026-12-06）。已在真机测试（RTX 4060、i5-12450H、24 GB 内存）。

## 下载

| 版本 | 大小 | 首次启动 |
|---|---|---|
| **完整版**（推荐） | 约 1.8 GB，分卷上传 | 不下载任何东西——运行时已内置 |
| **轻量版 / 便携版** | 113 MB | 首次启动下载约 1.5 GB 运行时，或复用旁边的已有运行时文件夹 |

两个版本都在 [Releases](https://github.com/sayyidlan/WinDroid/releases) 页面下载。完整包通过 GitHub Release 分发，不进 git（100 MB 文件上限）。国内连 Google 网络不稳定的话，直接下完整版。

> 先卸载 ApkStart——两者冲突。

## 亮点

- **默认带 Google Play 商店**——默认使用 Google Play x86_64 系统镜像，不是 AOSP（实验室里有开关可切回纯 AOSP）
- **一键 root**——自动用 Magisk 修补原版 ramdisk（Magisk 应用里还需手动点一下「选择并修补文件」）
- **真正的 Windows 窗口**——安卓应用以独立 Windows 窗口运行，带任务栏和开始菜单集成
- **GPU 加速带自动回退链**——黑屏时会探测真实渲染帧，自动逐级回退 GPU 后端
- **32 位 ARM 应用处理**——应用需要 32 位 ARM 库时（如微信）会明确提示，并提供 Play 商店 64 位版入口
- **完整打包版**——模拟器 + platform-tools + AEHD + Play 安卓 14 镜像全在包里，首次启动零下载
- **共享剪贴板、共享磁盘、拖放文件**——空闲时暂停运行时，几秒恢复
- **6 套主题**、首次运行引导向导、独立设置窗口、硬件加速界面
- **安装错误内联说明**——弹窗直接写清错误码含义、原因和确切修复步骤

<details>
<summary>按版本的完整功能列表</summary>

### v0.6.18
- **默认最大字体**——每次开机把安卓字体缩放设为 1.30；在「设置 → 显示 → 最大字体」切换

### v0.6.17
- **ADB 授权修复**——过期的 adb 密钥和快照状态全部清掉重建；一键修复会先验证 `adb devices` 显示 `device` 才报成功
- **相机**——虚拟场景后置相机、模拟前置相机，可在「设置 → 性能」切换
- **双向音频**——声音输出和麦克风输入都有；共享文件夹同步真正跑起来了（以前从没启动过）
- **全屏**——F11 / Esc，桌面窗口也适用

### v0.6.16
- **退出时杀掉全部虚拟机进程**——模拟器、qemu、adb 全部退出，不再闪黑框或窗口置顶
- **分辨率 + DPI**——6 档预设（540×960 到 1440×2560），字体随分辨率缩放；引导语言选择（8 种语言，默认英文）

### v0.6.15
- **桌面磁贴**——安卓主屏幕是应用库里的一等磁贴；应用列表每次打开都重新扫描，装的应用全显示
- **黑屏 / 崩溃捕获**——启动后 +10 秒和 +20 秒复查窗口；应用死了的话错误弹窗显示 logcat 第一条 FATAL 并提供一键软件渲染
- **32 位 ARM 应用**——应用因需要 32 位 ARM 库崩溃时（如微信），弹窗会说明并提供打开 Play 商店 64 位版

### v0.6.13
- **adb 下载 bug 修复（v0.6.12–v0.6.13）**——真正的 platform-tools 包只有 7.8 MB；v0.6.12 错误地要求 8 MiB，把每个完整下载都拒了。已改为 5 MB 并加 zip 内容、落盘和执行检查。下载失败会显示真实原因，不再甩锅杀毒软件
- **引导里选主题**——6 套主题实时生效含标题栏；v0.6.13 修复引导里文字不可见（写死的深色改为主题变量）

### v0.6.11
- **黑屏修复**——开机和启动应用时探测真实渲染帧；黑屏则逐级回退 GPU 后端（`host` → `angle_indirect` → `swangle` → `software` → `swiftshader`）并提供一键「切换软件渲染并重启」。重复应用窗口已修复，回退启动不再杀快照
- **数据目录迁移到 `%APPDATA%\windroid`**（旧的 `%APPDATA%\apkstart` 在 v0.6.11 首次启动时自动迁移）；adb.exe 被锁（EBUSY）导致的下载失败会在停掉锁定进程后重试，仍失败时给中文报错

### 核心功能（所有版本）
- 安卓应用以独立 Windows 窗口运行，带任务栏和开始菜单集成
- **默认 Google Play 商店**——默认 Google Play x86_64 镜像；实验室里的 Google 环境开关可切回纯 AOSP
- **Magisk 自动修补**——用 Magisk 应用修补原版 ramdisk 并装上修补版，一键 root（Magisk 里「选择并修补文件」那一下仍需手动）
- **Lawnchair 启动器**（开源，Apache-2.0）——一键从其官方 GitHub release 安装并设为默认主屏幕。Nova Launcher 是闭源的，不打包
- **6 套主题**（设置 → 显示）：纯黑（默认）、纯白、沙漠、绿洲、极客、自动（跟随系统）
- 首次运行引导向导：欢迎 → 选主题 → 下载安卓 14 运行时（约 1.5 GB，一次性；完整版跳过）→ Play 商店 / Magisk 选项 → 完成
- 独立设置窗口，需要重启的设置自动重启，硬件加速界面
- **安装错误弹窗内联修复**——安装失败时弹窗写清错误码含义、原因和确切步骤，不用再去查手册
- 共享剪贴板、共享 Windows 磁盘（`WinDroidShared`）、文件拖放
- 空闲时暂停运行时，几秒恢复
- **国内镜像回退**——实测所有国内安卓 SDK 镜像（清华、阿里、USTC、腾讯、163、华为、BFSU）均已失效（404），所以 `dl.google.com` 仍排第一，镜像作为下载器自动探测的候选；失败文案会直说国内连 Google 网络不稳定并建议用完整版

</details>

## 教程

### 1. 把分卷拼回完整版
完整版超过 2 GB，在 GitHub Releases 以分卷上传（`*.part-00`、`*.part-01`……）。把所有分卷下载到同一文件夹，然后合并：
```cmd
copy /b WinDroid-0.6.18-Full-Setup.exe.part-00+WinDroid-0.6.18-Full-Setup.exe.part-01 WinDroid-0.6.18-Full-Setup.exe
```
运行合并出的 `WinDroid-0.6.18-Full-Setup.exe` 安装——运行时已在里面，不用下载。

### 2. 给便携版加运行时（变成完整版）
轻量便携版不带运行时，运行时单独以分卷上传。把便携版变成可离线的完整版：
1. 从 [Releases](https://github.com/sayyidlan/WinDroid/releases) 页面下载**便携版**和**运行时**分卷（`runtime.zip.part-00`、`runtime.zip.part-01`……）
2. 把运行时分卷合并回一个文件：
   ```cmd
   copy /b runtime.zip.part-00+runtime.zip.part-01 runtime.zip
   ```
3. 解压 `runtime.zip`——得到 `runtime` 文件夹
4. 把 `runtime` 文件夹复制进便携版文件夹的 `resources\` 里，成为 `resources\runtime`
5. 便携版现在就是完整版了——从便携版文件夹运行 `WinDroid.exe`，首次启动不下载。

### 3. 用 Setup.exe 安装（Inno Setup）
1. 下载 `WinDroid-0.6.18-Portable-Setup.exe`（轻量，需要运行时）或 `WinDroid-0.6.18-Full-Setup.exe`（含运行时）
2. 先卸载 ApkStart——两者冲突
3. 运行 Setup.exe 跟着向导走。完整版装完直接能用，不用额外下载。

## 为什么做这个
- WSA 已停更，没 Play 商店、没 root、没更新
- 现有安卓模拟器要么笨重、慢、满屏广告，要么锁死
- 开发者和高级用户想要 root、ADB 和真正的安卓，不是围墙花园

## 原理
- 短期：基于 ApkStart 0.6.6 的 fork（RoutineMiku/apkstart，MIT）——Electron 外壳包 Google 的 QEMU 安卓模拟器，安卓 14 API 34，ADB——把默认值翻过来（默认 Play 商店、Magisk 自动修补），界面、主题、引导和错误处理全部重做。见 `docs-architecture.md`。
- 长期（路线 2，干净重构）：Hyper-V / WHPX + QEMU + AOSP x86_64 + 自研窗口桥，不依赖微软 WSA 闭源主机。

## 路线图
- 阶段 1：调研 - Waydroid、WSA、Anbox、QEMU、Hyper-V、GPU 直通 ✅
- 阶段 2：概念验证 - 在 Windows 虚拟机里启动安卓，把一个应用窗口放到桌面（基于 ApkStart 的原型）✅
- 阶段 3：Play 商店、APK 安装、GPU 加速 ✅（默认 Play，v0.6.11 的 GPU 回退链）
- 阶段 4：Root、Magisk 模块、ADB root、应用库（Magisk 自动修补 ✅，模块进行中）

## 状态
v0.6.18 是当前版本（2026-12-06），已在真机测试（RTX 4060、i5-12450H、24 GB 内存）。本仓库的源码为 v0.6.13（`src/`、`package.json`）；完整构建记录见 `BUILD_RESULT.md`。

## 构建
完整打包版：`node build/fetch-runtime.js build/runtime` 然后 `node build/pack.js --full`（Windows；Linux 上由构建虚拟机以 `verifyOnly` 组装）。轻量便携版：`node build/pack.js`（Windows），首次启动下载约 1.5 GB 运行时。1.78 GB 完整包通过 GitHub Releases 发布，永不推送到 git。

## 社区
- [官网](https://windroid.us.ci/)——下载和教程
- [Discord](https://discord.gg/Qmt93kEBf)——聊天、报 bug、提需求
- [GitHub Issues](https://github.com/sayyidlan/WinDroid/issues)——报 bug 和提需求
- [Releases](https://github.com/sayyidlan/WinDroid/releases)——下载最新版

## 免责声明
Android 是 Google LLC 的商标。本项目为独立项目，与 Google 或 Microsoft 无关。WinDroid 起源于 ApkStart 的 fork（MIT，RoutineMiku/apkstart）；原 MIT 许可证保留在 `LICENSE` 中。
