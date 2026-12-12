<div align="center">
  <img src="assets/logo.svg" alt="WinDroid logo" width="128" height="128">
  <h1>WinDroid</h1>
  <p><strong>Windows 上的安卓子系统</strong><br>像 WSA —— 但有 Play 商店和 root。</p>
  <p>
    <a href="https://github.com/sayyidlan/WinDroid/releases"><img src="https://img.shields.io/github/v/release/sayyidlan/WinDroid?label=Release&style=flat-square" alt="Release"></a>
    <img src="https://img.shields.io/badge/Windows-10%20%C2%B7%2011%20%C2%B7%20x64-0078D6?style=flat-square" alt="Windows 10 · 11 · x64">
    <img src="https://img.shields.io/badge/Android-14-3DDC84?style=flat-square" alt="Android 14">
    <img src="https://img.shields.io/badge/Rust-native-DEA584?style=flat-square" alt="Rust native">
  </p>
  <p><a href="README.md">English</a> · <a href="https://windroid.us.ci/">官网</a></p>
</div>

在 Windows 桌面上运行安卓应用，自带 Google Play、GPU 加速和 root。微软把 WSA 砍了，这是它的替代品，而且做到了 WSA 从没做到的事。

**当前版本：v1.0.0** —— 就一个原生应用。没有 Electron，没有网页套壳，没有便携版/完整版之分：`WinDroid-rust-win64.zip`（约 5 MB）里的 `WinDroid.exe` 加 `runtime.zip`（约 1.36 GB）。已在真机测试（RTX 4060、i5-12450H、24 GB 内存）。

## 社区
- [Discord](https://discord.gg/Qmt93kEBf) — 聊天、报 bug、提需求
- [GitHub Issues](https://github.com/sayyidlan/WinDroid/issues) — bug 和功能需求
- [Releases](https://github.com/sayyidlan/WinDroid/releases) — 下载最新版

## 教程 —— 几分钟跑起来

现在就一个版本。不用合并拆分文件，没有安装包变体。

### 1. 下载 WinDroid
从 [Releases](https://github.com/sayyidlan/WinDroid/releases) 页面（v1.0.0）下载 `WinDroid-rust-win64.zip`（约 5 MB）和 `runtime.zip`（约 1.36 GB），把 `WinDroid.exe` 解压到一个单独的文件夹里，比如 `D:\WinDroid\`。

### 2. 放资源包（或者让应用自己下载）
WinDroid 需要安卓资源包（`runtime.zip`，约 1.36 GB，zstd 瘦身版）。二选一：
- 自己下载 `runtime.zip`，放到 **`WinDroid.exe` 同一个文件夹** —— 首次启动自动检测、解压、展开；
- 或者直接运行 WinDroid —— 没找到资源包时，应用会提示帮你下载，带进度和完整性校验。

### 3. 运行，跟着引导走
运行 `WinDroid.exe`。首次引导会带你选语言、设置运行时、选选项（Play 商店、Magisk、Lawnchair 启动器、主题）。之后点应用磁贴打开，或者把 APK 拖进窗口安装。

> **请先卸载 ApkStart。** WinDroid 和 ApkStart 共用运行时和文件关联，两者会冲突。运行 WinDroid 之前先卸载 ApkStart。

## 为什么做这个
- WSA 已停更，没有 Play 商店，没有 root，没有更新
- 现有的安卓模拟器要么臃肿、要么卡、要么广告满天飞、要么锁死
- 开发者和高级用户要的是 root、ADB 和真正的安卓，不是围墙花园

## 功能
- **Rust 编写** —— 原生代码，没有 Electron。启动快，占用小
- **默认自带 Play 商店** —— 默认就是 Google Play x86_64 系统镜像，不是 AOSP；登录就能像真机一样装应用。实验室里有开关可以切回纯 AOSP
- **Magisk root** —— 一键 root，自动打补丁（Magisk 应用里点一下 Install → Select and Patch a File 仍需手动）；root 开关可逆
- **Lawnchair 启动器**（开源，Apache-2.0）—— 在安卓就绪之前就装好并设为默认桌面，不会先落到 Pixel 桌面。Nova 是闭源软件，不会捆绑
- **真实应用库** —— 所有可启动应用包括系统应用，真实名字、真实图标（从 APK 里提取）；应用只在 WinDroid 里打开，不往 Windows 同步快捷方式
- **GPU 加速** —— 宿主 GPU 渲染（RTX 4060 实测），黑屏时自动降级兜底
- **摄像头与音频** —— 虚拟场景后置摄像头、模拟前置摄像头，声音出、麦克风入都通
- **共享文件夹** —— Windows 和安卓双向共享文件
- **默认最大字体** —— 每次开机自动把安卓字体调到最大，设置里可关
- **15 种语言** —— 包括阿拉伯语、维吾尔语、哈萨克语（老字母），从右往左排版完整支持
- **两个主题** —— 暖阳（浅色）和深夜（深色），默认按时间自动切换，设置里可手动选
- **首次引导** —— 先选语言，再设置运行时和选项，界面与应用同一设计语言
- **实验室** —— 实验性功能：谷歌环境开关、Magisk 等
- **退出干净** —— 退出时模拟器、qemu、adb 进程全部杀干净；不闪黑框，窗口不置顶
- **内置使用手册** —— 详细、多语言，常见错误都有排查方法

## 原理
WinDroid 是一个原生 Rust 应用（egui/eframe 界面，没有 Electron，没有网页套壳），驱动谷歌 QEMU 安卓模拟器，运行 Android 14（API 34）Google Play x86_64 系统镜像，通过 ADB 控制。资源包（模拟器 + platform-tools + 系统镜像）放在 exe 旁边自动检测；安卓数据在 `%APPDATA%\windroid`。

WinDroid 最初是 ApkStart（RoutineMiku/apkstart，MIT）的 fork；v1.0.0 是原生 Rust 重写。原始 MIT 许可证保留在 `LICENSE`。

## 路线图
- 每个应用独立 Windows 窗口 —— v1.0.0 还没有，目前应用在安卓桌面窗口里打开
- 更多实验室实验功能
- 资源包更小、首次启动更快

## 从源码构建
```powershell
cargo build --release
```
产物是 `target\release\WinDroid.exe`。注意：`assets/` 下的二进制字体/logo 还没全部进 git；发布的 exe 里是内嵌好的。

## 声明
Android 是 Google LLC 的商标。本项目是独立项目，与 Google、Microsoft 无关。
