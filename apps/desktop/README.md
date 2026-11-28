# Trove Desktop (`apps/desktop`)

Native cross-platform desktop wrapper and installer packaging for **Trove HQ Studio** on **Linux**, **Windows**, and **macOS**, powered by [Tauri v2](https://v2.tauri.app/) and backed by the embedded Rust `trove-server` + `trove-memory` SQLite WAL engine.

## Features

- **Embedded local daemon**: Automatically starts `trove-server` on `127.0.0.1:7370` in a background Tokio runtime (or attaches to an already-running local daemon).
- **Native system tray**: Quick access to **Open Trove HQ**, **Quick Capture**, **Run Dream Cycle**, and **Quit**.
- **Global shortcut**: Press `CmdOrCtrl+Shift+M` from anywhere to reveal Trove HQ and open Quick Capture.
- **Tauri IPC commands**:
  - `get_server_url` — returns `http://127.0.0.1:7370`
  - `get_health` — returns live HTTP daemon health + SQLite vault counts
  - `trigger_dream` — runs deterministic memory consolidation & profile synthesis
- **Zero cloud egress by default**: All memories live in your platform-native local vault:
  - Linux: `$XDG_DATA_HOME/trove/trove.db` (default `~/.local/share/trove/trove.db`)
  - Windows: `%APPDATA%\Trove\trove.db`
  - macOS: `~/Library/Application Support/Trove/trove.db`

---

## Prerequisites

- **Rust** (stable toolchain, 1.80+)
- **Node.js** 20+ and **npm**

### Linux Dependencies (Ubuntu / Debian)

```bash
sudo apt-get update
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev \
  libgtk-3-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  patchelf \
  rpm
```

### Windows Dependencies

- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) (Desktop development with C++)
- WebView2 Runtime (pre-installed on Windows 11 and modern Windows 10)
- Optional for standalone NSIS builds: [NSIS](https://nsis.sourceforge.io/) (`makensis`)

### macOS Dependencies

- Xcode Command Line Tools (`xcode-select --install`)

---

## Development

```bash
cd apps/desktop
npm install
npm run dev
```

---

## Building Installers

### Linux (`.AppImage`, `.deb`, `.rpm`)

```bash
cd apps/desktop
npm install
npm run build:linux
```

Artifacts are emitted to `apps/desktop/src-tauri/target/release/bundle/`:
- `appimage/Trove_0.2.0_amd64.AppImage`
- `deb/Trove_0.2.0_amd64.deb`
- `rpm/Trove-0.2.0-1.x86_64.rpm`

Freedesktop metadata lives in:
- `apps/desktop/linux/co.velofy.trove.desktop`
- `apps/desktop/linux/co.velofy.trove.metainfo.xml`

### Windows (`.msi`, `.exe` NSIS)

```powershell
cd apps/desktop
npm install
npm run build:windows
```

Artifacts are emitted to `apps/desktop/src-tauri/target/release/bundle/`:
- `msi/Trove_0.2.0_x64_en-US.msi`
- `nsis/Trove_0.2.0_x64-setup.exe`

You can also package the lightweight Rust launcher (`crates/trove-desktop`) directly with NSIS:

```powershell
cargo build --release --manifest-path crates/trove-desktop/Cargo.toml
makensis /DVERSION=0.2.0 /DSOURCE_DIR=..\..\crates\trove-desktop\target\release apps\desktop\windows\installer.nsi
```

### macOS (`.dmg`)

```bash
cd apps/desktop
npm install
npm run build:macos
```

Artifacts are emitted to `apps/desktop/src-tauri/target/release/bundle/dmg/`.
(For the pure SwiftUI macOS & iOS apps, see `apps/apple/TroveMac` and `apps/apple/TroveiOS`.)

---

## Lightweight CLI / App-Window Launcher (`crates/trove-desktop`)

If you prefer a minimal binary without WebKit/Tauri dependencies, build `crates/trove-desktop`:

```bash
cargo build --release --manifest-path crates/trove-desktop/Cargo.toml
./crates/trove-desktop/target/release/trove-desktop --status
./crates/trove-desktop/target/release/trove-desktop --print-config
./crates/trove-desktop/target/release/trove-desktop --headless
```
