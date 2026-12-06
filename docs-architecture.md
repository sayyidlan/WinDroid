# WinDroid Architecture - Route 2 (clean rebuild)

Decision: clean rebuild, no Microsoft WSA closed-source host.

## Stack
- Host: Windows 11 x64, Hyper-V / WHPX
- VM: QEMU + WHPX, no custom hypervisor
- Guest: AOSP / LineageOS x86_64, custom kernel with KernelSU, binder, virtio-gpu
- Display: Wayland compositor (Weston) in guest, one surface per Android Activity; host receives frames via vsock / shared memory and draws Win32 windows
- Input / audio / network: virtio-input, PulseAudio/socket, Hyper-V virtual switch / NAT

## Phase 2 prototype (first)
1. Waydroid in WSL2: WSL2 + Ubuntu, custom WSL kernel with binder, Waydroid GAPPS image, WSLg to Windows desktop
2. Acceptance: one app opens as its own window, network works, Play Store logs in, record GPU on RTX 4060 (hardware vs SwiftShader fallback)

## Phase 2 second step (if prototype passes)
- Host: C++ / C# Windows service + tray app, VM lifecycle, Start menu registration, APK double-click install, clipboard / file sharing
- Guest: AOSP x86_64 build, KernelSU, Magisk as optional switch, root toggle reversible

## Biggest risks
1. Window compositor: per-app Win32 windows, scaling, minimize, focus, IME, DPI - hardest part
2. NVIDIA GPU: RTX 4060 often falls back to SwiftShader software rendering, test virtio-gpu / virgl / gfxstream on WHPX early
3. ARM translation + Play certification: libhoudini / libndk are extracted closed binaries, Play device ID registration can change - keep both as independently upgradable plugins, not baked into the system image

## Reference implementations (read only, do not copy closed binaries)
- **ApkStart (RoutineMiku/apkstart, MIT)** - the closest working reference, study this first: Electron shell around Google's official QEMU-based Android Emulator, Android 14 (API 34) system image, ADB. Double-click APK in Explorer installs it, extracts the real icon to .ico, creates Desktop + Start menu shortcuts, each app opens as its own resizable window. No Hyper-V / WSL kernel needed, QEMU user-mode NAT, no virtual adapters, background pre-warm + Quickboot snapshots (~3s to window). v0.6.4 adds mic input and GPU acceleration on AMD/Intel. Correction: it does NOT ship Play Store by default - the base image is AOSP, the Google Play x86_64 image is an optional ARM-compatibility switch in settings. Limitations to fix in WinDroid: Play Store built in by default, no Magisk/KernelSU root, runtime is unrooted (file sync by copying, not mounting). WinDroid = ApkStart-style shell + Play Store by default + root + deeper Windows integration.
- MagiskOnWSALocal (LSPosed): patches official WSA with Magisk + Play Store - same idea, but depends on discontinued WSA
- WSABuilds / WSA-Next: reuse Microsoft WSA host + replace system image - closest working single-window reference
- Waydroid: LXC container + binder + Wayland, GPL-3.0
- Android-x86 / Bliss OS: x86 HAL, Mesa / virtio-gpu
