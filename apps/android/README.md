# Trove Android (`co.velofy.trove`)

Native Android Kotlin + Jetpack Compose + Material 3 client for **Trove** — a 100% offline-capable personal & engineering memory engine with a Supermemory.ai-inspired editorial UI, interactive Memory Graph Canvas, 4-signal Hybrid RRF Search & Budgeted Recall Workbench, Always-On User Profile Brain, Dream Consolidation Studio, Android Share Sheet capture, and optional bidirectional Lamport sync with `trove-server`.

---

## Architecture

- **UI Layer (`co.velofy.trove.ui`)**
  - `theme/TroveTheme.kt`: Editorial **Paper Light** (`#FFFFFF` / `#F7F7F8` / `#091120` / `#175CD4`) and **Obsidian Night** (`#050608` / `#0D0F13` / `#FFFFFF` / `#8AB4FF`) palettes with Serif headlines, Sans-Serif body copy, and Monospace metadata/scores.
  - `graph/MemoryGraphCanvas.kt`: Custom Jetpack Compose `Canvas` with `detectTransformGestures` (pinch-to-zoom + pan) and `detectTapGestures` (hit-testing). Renders **Document** nodes as rounded rectangles (`■`) and **Memory** nodes as hexagons (`⬡`) with Ebbinghaus retention rings, Console dot-grid mode, cubic Bezier edges styled by `EdgeKind` (`updates` cobalt, `extends` emerald, `derives` violet dashed, `contradicts` crimson dashed, `references` slate), and a lineage + supersede bottom sheet.
  - `screens/HomeFeedScreen.kt`: Namespace switcher pill, light/night toggle, class filter chips, swipe-to-graph / swipe-to-delete stream cards, and Quick Capture modal sheet.
  - `screens/SearchRecallScreen.kt`: Hybrid Search & Budgeted Recall Workbench with 4-signal RRF micro-bars (`BM25`, `VEC`, `GRAPH`, `REC`), mode switcher (`Hybrid`, `Memories`, `Chunks`), character budget slider, and one-tap clipboard copy.
  - `screens/ProfileBrainScreen.kt`: Always-on synthesized User Profile Brain (Static Facts, Dynamic Context, and `preferences` / `decisions` / `conventions` / `goals` buckets).
  - `screens/DreamStudioScreen.kt`: Text/URL ingestion, offline Dream consolidation + Approve/Decline review queue for `DERIVES` inferred memories, and `trove-server` sync configuration.
  - `MainActivity.kt`: Edge-to-edge `ComponentActivity` hosting Compose `Scaffold` + 5-tab Navigation Compose bar.
  - `ShareReceiverActivity.kt`: Translucent bottom-sheet `ACTION_SEND` (`text/plain`) receiver allowing one-tap capture of links, quotes, and notes from Chrome or any Android app.
- **State Layer (`co.velofy.trove.viewmodel`)**
  - `TroveViewModel.kt`: Unidirectional Data Flow (UDF) with a single immutable `TroveUiState` `StateFlow` collected via `collectAsStateWithLifecycle()`.
- **Data & Engine Layer (`co.velofy.trove.data`)**
  - `TroveModels.kt`: `@Serializable` models matching Trove's unified v1 API.
  - `TroveRanker.kt`: Pure-Kotlin Okapi BM25, character-trigram cosine similarity, Ebbinghaus temporal decay, 4-signal Reciprocal Rank Fusion (RRF), and deterministic force-directed graph layout.
  - `TroveLocalStore.kt`: Real Android `SQLiteOpenHelper` database (WAL mode, FTS4 full-text index, `sync_changelog`, Lamport clock, offline Dreaming & Profile synthesis).
  - `TroveNativeBridge.kt`: JNI bindings for Rust `libtrove_ffi.so` with safe automatic fallback to `TroveLocalStore` when native `.so` binaries are not bundled in debug builds.
  - `TroveApiClient.kt`: Async OkHttp + Kotlinx Serialization v1 HTTP client (`http://10.0.2.2:7370` default for emulator host loopback, or any LAN / Tailscale / HTTPS URL with optional Bearer auth).
  - `TroveRepository.kt`: Local-first coordinator with bidirectional conflict-free `SyncDelta` reconciliation.

---

## Building & Running Tests

### Prerequisites
- JDK 17+
- Android SDK Platform 35 (`compileSdk = 35`, `minSdk = 26`)
- Gradle 8.10+ (or Android Studio Ladybug / Meerkat+)

### CLI Commands (run inside `apps/android/`)

```bash
# Run JVM unit tests (serialization, RRF fusion, Ebbinghaus decay, graph layout)
gradle testDebugUnitTest

# Assemble debug APK (works immediately with JVM SQLite offline fallback)
gradle assembleDebug

# Install & launch on a connected device or emulator
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n co.velofy.trove.debug/co.velofy.trove.ui.MainActivity
```

### Testing Share Sheet Capture via ADB
```bash
adb shell am start \
  -a android.intent.action.SEND \
  -t text/plain \
  --es android.intent.extra.SUBJECT "Trove Local-First Notes" \
  --es android.intent.extra.TEXT "https://trove.velofy.co — Offline-first personal memory engine" \
  -n co.velofy.trove.debug/co.velofy.trove.ui.ShareReceiverActivity
```

---

## Cross-Compiling Rust FFI (`libtrove_ffi.so`) with `cargo-ndk`

`TroveNativeBridge` automatically loads `libtrove_ffi.so` when present under `app/src/main/jniLibs/{arm64-v8a,x86_64}/` and transparently falls back to the offline JVM SQLite engine otherwise.

1. Install Android Rust targets and `cargo-ndk`:
   ```bash
   rustup target add aarch64-linux-android x86_64-linux-android
   cargo install cargo-ndk
   ```

2. Export `ANDROID_NDK_HOME` (NDK r27+ recommended) and build from the repository root:
   ```bash
   cargo ndk \
     -t arm64-v8a \
     -t x86_64 \
     -o apps/android/app/src/main/jniLibs \
     build --release -p trove-ffi
   ```

3. Verify the resulting shared objects:
   ```bash
   ls -lh apps/android/app/src/main/jniLibs/*/libtrove_ffi.so
   ```

4. Rebuild the Android APK — `Dream Studio → Sync Server Bridge` will automatically display `Engine: trove-ffi (Rust JNI)`.

---

## Syncing with `trove-server`

- **Android Emulator**: Leave the default server URL at `http://10.0.2.2:7370` (routes directly to `127.0.0.1:7370` on the host machine).
- **Physical Device (LAN / Tailscale)**: Open **Dream → Sync Server Bridge**, enter your host's Tailscale or LAN URL (e.g., `http://100.x.y.z:7370` or `https://trove.tailnet.ts.net`), paste your optional Bearer token, tap **Test**, then **Sync Now**.

---

## Release APK / AAB Signing

Do **not** commit keystores or passwords into Git. Configure release signing via environment variables or `~/.gradle/gradle.properties`:

```bash
# 1. Generate an upload keystore (one-time)
keytool -genkeypair -v \
  -keystore ~/.trove-android-release.jks \
  -keyalg RSA -keysize 2048 -validity 10000 \
  -alias trove-release

# 2. Build minified & shrunk release bundle (R8 + ProGuard rules in app/proguard-rules.pro)
gradle bundleRelease \
  -Pandroid.injected.signing.store.file=$HOME/.trove-android-release.jks \
  -Pandroid.injected.signing.store.password="$TROVE_STORE_PASS" \
  -Pandroid.injected.signing.key.alias=trove-release \
  -Pandroid.injected.signing.key.password="$TROVE_KEY_PASS"
```

Outputs are generated at:
- APK: `app/build/outputs/apk/release/app-release.apk`
- Play Store AAB: `app/build/outputs/bundle/release/app-release.aab`
