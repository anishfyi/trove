# TroveiOS — Native iOS 17+ / iPadOS SwiftUI App + Share Extension

Native iPhone & iPad companion for **Trove**, powered by `../Packages/TroveKit` (Swift 6), offline-first `LocalHybridEngine`, App Group sharing (`group.co.velofy.trove`), Siri/Shortcuts `AppIntents`, and LAN/Tailscale `trove-server` delta sync.

## Features

- **Adaptive iPhone & iPadOS Navigation**: Native `TabView` on iPhone, editorial `NavigationSplitView` on iPad.
- **Memory Stream**: Pull-to-sync, class filter pills, swipe-to-supersede and swipe-to-forget actions.
- **Interactive Touch Graph Canvas**: Pinch-zoom & pan `Canvas` rendering Document rectangles + Memory hexagons + typed Bezier edges with a bottom sheet node & lineage inspector.
- **Always-On Profile Brain & Hybrid RRF Recall**: Inspect Static/Dynamic/Buckets profile cards and assemble token-budgeted Markdown context packs with BM25/Vector/Graph/Recency score bars.
- **iOS Share Sheet Extension (`TroveShareExtension`)**: Capture URLs or selected text from Safari or any app directly into the shared App Group queue for immediate ingestion + dreaming.
- **Siri & Shortcuts (`AppIntents`)**: Built-in `RememberIntent` and `RecallMemoryIntent` exposed via `TroveAppShortcuts`.

## Generate & Build for Simulator / Device

```bash
cd apps/apple/TroveiOS
xcodegen generate
xcodebuild -project TroveiOS.xcodeproj \
  -scheme TroveiOS \
  -configuration Debug \
  -destination 'platform=iOS Simulator,name=iPhone 16 Pro' \
  build
```

## Archive for TestFlight

1. Open `TroveiOS.xcodeproj` in Xcode 16+.
2. Set your Apple Developer **Team** and register App Group `group.co.velofy.trove` on both `TroveiOS` and `TroveShareExtension` targets.
3. Run:

```bash
xcodebuild archive \
  -project TroveiOS.xcodeproj \
  -scheme TroveiOS \
  -configuration Release \
  -archivePath build/TroveiOS.xcarchive \
  -destination 'generic/platform=iOS'
```

4. Upload `build/TroveiOS.xcarchive` via Xcode Organizer or `xcrun altool` / `xcodebuild -exportArchive` to App Store Connect TestFlight.
