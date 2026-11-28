# GOAL: Trove Unified Monorepo — Deep Memory Architecture, Cross-Platform Native Apps & Supermemory-Grade HQ

Status: IN_PROGRESS

## Objective

Consolidate all Trove repositories (`anishfyi/trove`, `velofy/trove-pro`, `anishfyi/trove-site`) into a single unified monorepo at `https://github.com/anishfyi/trove` (deleting redundant repos after verified push & Pages cutover), and build Trove into a flagship local-first knowledge storage and retrieval memory layer with native apps across every platform and an editorial Supermemory-grade HQ web app & site.

## Concrete Success Criteria (verified by `.dexter/vortex/eval.sh`)

1. **Deep Knowledge Storage & Retrieval Memory Layer (Rust Workspace)**:
   - `crates/trove-memory`: SQLite WAL + FTS5 BM25 + Built-in Hybrid Dense/Sparse Vector Index (local deterministic subword+feature-hash embeddings + pluggable neural embedder) + Temporal Fact-on-Fact Knowledge Graph (`Updates`, `Extends`, `Derives`, `References`, `Contradicts`, `DependsOn`, `Contains`) + Immutable Revision Ledger + Optimistic Concurrency + Atomic Supersession + Ebbinghaus Temporal Decay & `forget_after` Expiration + Dreaming Consolidation Engine + Always-On Static/Dynamic/Bucket Profiles + CRDT-friendly Sync Changelog + Hybrid RRF (Vector + BM25 + Graph + Recency) Retrieval + Budgeted Context Packer + Full backward-compatible Book/Chapter/Entry Library + Seed Corpus.
   - `crates/trove-retrieve`: Fix all ranking defects from `evals/BASELINE.md` and achieve honest measured retrieval quality on `evals/queries.json`:
     - `ask` Recall@1 >= 0.50, Recall@5 >= 0.85, MRR >= 0.65
     - `query` Recall@5 >= 0.60, MRR >= 0.40
   - `crates/trove-mcp`: Full read+write MCP server (stdio + HTTP) exposing `search_memory`, `get_profile`, `add_memory`, `forget_memory`, `supersede_memory`, `get_graph`, `query_codebase`, `list_spaces` + resources.
   - `crates/trove-server`: Axum HTTP server (`127.0.0.1:7370`) unifying v1 Namespace/Memory/Search/Recall/Profile/Graph/Dream/Sync API, legacy `trove-pro` Library/Book/Entry/Import/Export/Health API, MCP HTTP endpoint, loopback+bearer-token security, and embedded HQ Studio SPA.
   - `crates/trove-ffi`: C-ABI FFI crate (`cdylib` + `staticlib` + `rlib`) with `include/trove_ffi.h` and passing FFI round-trip tests for Swift/Kotlin/Desktop embedding.
   - `crates/trove-cli`: Unified `trove` CLI (`serve`, `mcp`, `index`, `query`, `ask`, `remember`, `forget`, `profile`, `dream`, `graph`, `sync`, `ship`, `tools`, `export`, `import`, `status`, REPL).
   - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all pass with zero warnings.

2. **Cross-Platform Native Apps (`apps/`)**:
   - **Swift Multiplatform (`apps/apple/`)**:
     - `apps/apple/Packages/TroveKit`: Swift 6 SPM core library (Models, Async HTTP + Sync Client, C-FFI bindings, Deterministic Graph Layout, Hybrid Local Cache, Editorial Theme tokens) — MUST compile and pass `swift test` on Linux.
     - `apps/apple/TroveMac`: Native macOS SwiftUI app (MenuBarExtra quick-capture, Spotlight Recall, Interactive Canvas Memory Graph, Profile Brain, Embedded daemon bridge, XcodeGen `project.yml`).
     - `apps/apple/TroveiOS`: Native iOS/iPadOS SwiftUI app (TabView Memory Stream, Interactive Graph Canvas, Profile Brain, Quick Capture, Share Extension, AppIntents, Offline Sync, XcodeGen `project.yml`).
   - **Android (`apps/android/`)**:
     - Native Kotlin + Jetpack Compose + Material 3 Gradle project (`settings.gradle.kts`, `build.gradle.kts`, `app/build.gradle.kts`, `AndroidManifest.xml`, `TroveTheme.kt`, UDF ViewModels + StateFlow, Interactive Canvas `MemoryGraphCanvas.kt`, Hybrid Search/Recall, Profile Brain, `ShareReceiverActivity.kt`, JNI `TroveNativeBridge.kt`, local SQLite/Room store, Sync client, unit tests).
   - **Linux & Windows Desktop (`apps/desktop/` & `crates/trove-desktop`)**:
     - Compilable Rust `trove-desktop` native desktop shell crate (launches embedded `trove-server` on loopback, manages data dir, native OS notifications/tray/browser-app-window launch, Linux `.desktop` + AppImage/deb/rpm packaging, Windows `.msi`/NSIS + Tauri v2 `tauri.conf.json` + cross-platform release CI `.github/workflows/release-apps.yml`).

3. **Supermemory.ai-Inspired Editorial HQ Design & Interactive Studio (`site/` + embedded in `crates/trove-server`)**:
   - Light-first editorial paper canvas (`#ffffff` / `#f7f7f8`, `#091120` ink, `#175cd4` cobalt, `#734fde` dreaming violet) with smooth scroll-triggered `[data-night]` obsidian `#050608` inversion.
   - Typography: Newsreader (editorial serif) + Geist (UI/body) + Geist Mono (technical/CLI/ASCII).
   - Desktop left Navigation Rail with scroll veil, interactive Compute Plate SVG (`input -> dream -> graph -> context`), 3-column editorial pillars with blue-noise texture, asymmetric Bento Grid (`1.25fr 1fr 1fr`) with tinted Trove Brain card, interactive animated Cost/Latency Curve SVG with real eval benchmarks, real-time 48x48 Navier-Stokes Fluid ASCII/Pixel Canvas in Night Deployment band.
   - Deep interactive HQ Studio (`/app/` and embedded in `trove serve`): Memory Graph Canvas (rectangular doc nodes, hexagonal memory nodes, typed edges, Console/Consumer views, inspector, pan/zoom), Always-On Profile Brain (Static/Dynamic/Buckets), Hybrid Search & Budgeted Recall Workbench, Ingestion & Dreaming Studio (extract, approve/decline derivations, supersede with revision history), live `:7370` bridge + full offline engine.
   - `site/tests/*.test.mjs` pass under `node --test`, plus `plugins/trove/tests/render.test.sh` passes.

4. **Single-Repo Consolidation & Cutover**:
   - Unified monorepo committed & pushed cleanly to `https://github.com/anishfyi/trove`.
   - `.github/workflows/pages.yml` deploys `site/` with `CNAME: trove.velofy.co` from `anishfyi/trove`.
   - Redundant GitHub repos (`velofy/trove-pro`, `anishfyi/trove-site`) deleted AFTER push verification & local bundle backups.
   - Redundant local Trove clones cleaned up cleanly.
