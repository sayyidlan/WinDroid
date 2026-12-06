# WinDroid
**Windows Subsystem for Android, with root**

Run Android apps on your Windows desktop, with Google Play, GPU acceleration, and root access built in. Microsoft killed WSA. This is the replacement, and it does what WSA never did.

## Why
- WSA is discontinued, no Play Store, no root, no updates
- Existing Android emulators are heavy, slow, full of ads, or locked down
- Developers and power users want root, ADB, and real Android, not a walled garden

## Features (planned)
- Android apps in individual Windows windows, with taskbar and Start menu integration
- Google Play Store built in, install APKs by double-clicking
- GPU acceleration for games
- **Root access built in** - Magisk / KernelSU support, ADB root, system file access
- Shared clipboard, shared Windows drives, file drag and drop
- Pause the runtime when idle, resume in seconds

## How it works (planned)
- Clean rebuild, no Microsoft WSA closed-source host
- Virtualized Android runtime in the background, with hardware acceleration (Hyper-V / WHPX + QEMU)
- Host service and window compositor forward Android app windows to individual Windows windows, like WSM does for macOS
- Guest agent handles keyboard mapping, clipboard, file sharing, and root access

## Roadmap
- Phase 1: Research - Waydroid, WSA, Anbox, QEMU, Hyper-V, GPU passthrough
- Phase 2: Proof of concept - boot Android in a VM on Windows, get one app window on the desktop
- Phase 3: Play Store, APK install, GPU acceleration
- Phase 4: Root, Magisk modules, ADB root, app library

## Status
Research stage. This is a hard project. Contributions welcome.

## Disclaimer
Android is a trademark of Google LLC. This is an independent project and is not affiliated with Google or Microsoft.
