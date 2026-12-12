# 贡献指南

欢迎提交 Issue 和 Pull Request。WinDroid v1.0.0 是原生 Rust 应用（egui/eframe），没有 Electron、没有网页套壳。

## 开发环境

- Windows 10/11 x64
- Rust stable（`rustup` 安装）
- 构建：`cargo build --release`，产物 `target\release\WinDroid.exe`
- 测试：`cargo test`

注意：`assets/` 下的二进制字体/logo 还没全部进 git，本地构建需要补齐（发布的 exe 里是内嵌好的）。

## 代码约定

- 与安卓侧交互一律走 ADB 封装模块，不要在各处直接拼 adb 命令。
- 所有子进程必须隐藏窗口（`hidden_command`），不许弹黑框。
- 界面文案走 i18n，15 种语言（含 RTL）都要齐，不能一半英文一半中文。
- 版本号保持 v1.0.0，只有维护者明确说升才升。
