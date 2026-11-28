# TroveMac — Native macOS 14+ SwiftUI HQ Studio

Native macOS companion & HQ Studio for **Trove**, linked directly against `../Packages/TroveKit` (Swift 6) and designed with Trove's editorial Paper-Light (`#FFFFFF` / `#F7F7F8`, ink `#091120`, cobalt `#175CD4`, dreaming violet `#734FDE`) and Obsidian-Night (`#050608`) theme.

## Features

- **HQ Studio Split Workspace**: Fixed editorial left Navigation Rail (`Memory Stream`, `Graph Canvas`, `Profile Brain`, `Hybrid Recall`, `Dreaming Studio`, `Sync & Daemon`).
- **Interactive Memory Graph Canvas**: SwiftUI `Canvas` rendering Document rectangles + Memory hexagons, typed cubic Bezier edges (`updates`, `extends`, `derives`, `references`, `contradicts`, `depends_on`, `contains`), Console dot-grid mode, pan/zoom gestures, and a lineage + supersession inspector.
- **MenuBarExtra Quick-Capture & Instant Recall**: Always one click away in the macOS menu bar.
- **Cmd+K Spotlight Recall & Local Daemon Controller**: Auto-connects to or spawns `trove serve` on `127.0.0.1:7370`, with seamless offline fallback via `LocalHybridEngine`.

## Prerequisites

- macOS 14.0+ (Sonoma or Sequoia)
- Xcode 16.0+
- [XcodeGen](https://github.com/yonaskolb/XcodeGen) (`brew install xcodegen`)
- Optional: Build the Rust CLI first (`cargo build --release -p trove-cli -p trove-mcp`) so the post-build script bundles `trove` and `trove-mcp` inside `Trove.app/Contents/Resources/bin/`.

## Generate & Build

```bash
cd apps/apple/TroveMac
xcodegen generate
xcodebuild -project TroveMac.xcodeproj \
  -scheme TroveMac \
  -configuration Release \
  -destination 'platform=macOS' \
  build
```

To open in Xcode:

```bash
open TroveMac.xcodeproj
```
