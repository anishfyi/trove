<p align="center">
  <img src="logo.svg" alt="Trove: local-first memory and context engine" width="144" height="144">
</p>

<h1 align="center">Trove</h1>

<p align="center"><strong>Local-first memory, temporal knowledge graph, and budgeted context engine for coding agents and engineers.</strong></p>

<p align="center">
  <a href="https://github.com/anishfyi/trove/releases/latest"><img src="https://img.shields.io/github/v/release/anishfyi/trove?color=175cd4&label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/anishfyi/trove?color=091120" alt="MIT license"></a>
  <a href="https://trove.velofy.co/"><img src="https://img.shields.io/badge/hq-trove.velofy.co-734fde" alt="Trove HQ"></a>
  <a href="docs/ARCHITECTURE.md"><img src="https://img.shields.io/badge/docs-ARCHITECTURE.md-175cd4" alt="Architecture"></a>
</p>

---

Coding agents start every session amnesic and waste most of their context window re-reading files they have already seen. Trove fixes both problems locally in one unified Rust monorepo:

- **SQLite WAL Memory Engine (`trove-memory`)**: Single-file ACID storage with FTS5 BM25, deterministic 256-dim int8-quantized embeddings (plus a pluggable neural `Embedder` trait), a temporal fact-on-fact graph (`Updates`, `Extends`, `Derives`, `References`, `Contradicts`, `DependsOn`, `Contains`), an immutable revision ledger, and CRDT-friendly Lamport sync.
- **Dreaming & Always-On Profile Brain**: Extracts atomic facts, decisions, conventions, and gotchas; detects supersession and enrichments automatically; applies Ebbinghaus exponential decay with access reinforcement; and synthesizes `static_facts`, `dynamic_context`, and topical `buckets`.
- **4-Signal Hybrid RRF & Budgeted Context Packing**: Fuses BM25, dense vectors, 1-hop graph proximity, and temporal retention inside strict token or character budgets, alongside tree-sitter codebase indexing (`L1` symbols through `L4` architecture).
- **Fail-Closed Security & Native Apps**: Unconditional secret scrubbing via `trove-redact` before any LLM call or handoff export, loopback-only default server (`127.0.0.1:7370`), zero sign-in, and native apps for macOS, iOS/iPadOS, Android, Linux, Windows, and Web HQ Studio.

Live site & interactive Studio: **[https://trove.velofy.co/](https://trove.velofy.co/)** | Deep design: **[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)**

---

## Quickstart (CLI)

Install the prebuilt binary or build from source with Rust:

```bash
# Option A: prebuilt release binary
curl -fsSL https://trove.velofy.co/install.sh | bash

# Option B: build from source in this monorepo
git clone https://github.com/anishfyi/trove
cd trove && cargo build --release -p trove-cli
```

Core workflow:

```bash
# 1. Index a repository into layered symbols, modules, subsystems, and architecture (.trove/)
trove index

# 2. Ask across troves, repo docs, code index, and installed tools (100% offline by default)
trove ask "why do we use sqlite wal mode?" --budget 1500

# 3. Record a durable decision, convention, or gotcha (checked by Secret Guard)
trove remember "Use SQLite WAL + FTS5" --type decision \
  --body "Concurrent MCP reads never block indexing or dreaming writes."

# 4. Run dreaming consolidation (extracts facts, Updates/Extends/Derives edges, Ebbinghaus decay)
trove dream

# 5. Inspect the always-on synthesized User Profile Brain and temporal memory graph
trove profile
trove graph

# 6. Launch the loopback HTTP API + embedded HQ Studio (http://127.0.0.1:7370)
trove serve

# 7. Run the MCP server over stdio for Claude Code, Dexter, Cursor, Codex, OpenCode, or pi
trove mcp serve

# 8. Generate sanitized developer handoff docs with secrets and PII stripped fail-closed
trove ship --repo .
```

Other CLI commands: `trove query <text> --budget 2000`, `trove forget <id>`, `trove sync`, `trove export`, `trove import`, `trove tools`, `trove status`, and `trove` (no arguments) for the interactive REPL.

---

## Measured Retrieval Benchmarks

Every metric below is reproduced directly from the open-source 16-query harness (`evals/queries.json`: 4 exact, 4 synonym, 4 symbol, 4 why; `ask` corpus = 46 docs, `query` corpus = 10 historical objects + indexed repo):

```bash
cargo test -p trove-retrieve --test eval -- --nocapture
```

| System / Class | n | S4 Baseline R@1 | Upgraded R@1 | S4 Baseline R@5 | Upgraded R@5 | S4 Baseline MRR | Upgraded MRR | S4 Baseline nDCG@5 | Upgraded nDCG@5 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `ask/exact` | 4 | 0.000 | **0.750** | 1.000 | **1.000** | 0.458 | **0.875** | 0.598 | **0.908** |
| `ask/synonym` | 4 | 0.000 | **1.000** | 0.500 | **1.000** | 0.208 | **1.000** | 0.283 | **1.000** |
| `ask/symbol` | 4 | 0.000 | **1.000** | 1.000 | **1.000** | 0.417 | **1.000** | 0.565 | **1.000** |
| `ask/why` | 4 | 0.000 | **1.000** | 0.750 | **1.000** | 0.227 | **1.000** | 0.329 | **1.000** |
| **`ask/ALL`** | **16** | **0.000** | **0.938** | **0.812** | **1.000** | **0.328** | **0.969** | **0.444** | **0.977** |
| `query/exact` | 4 | 0.000 | **1.000** | 0.000 | **1.000** | 0.077 | **1.000** | 0.000 | **1.000** |
| `query/synonym` | 4 | 0.000 | **1.000** | 0.000 | **1.000** | 0.042 | **1.000** | 0.000 | **1.000** |
| `query/symbol` | 4 | 0.000 | **0.500** | 0.000 | **1.000** | 0.076 | **0.750** | 0.000 | **0.815** |
| `query/why` | 4 | 0.000 | **1.000** | 0.000 | **1.000** | 0.076 | **1.000** | 0.000 | **1.000** |
| **`query/ALL`** | **16** | **0.000** | **0.875** | **0.000** | **1.000** | **0.068** | **0.938** | **0.000** | **0.954** |

- **Timing (16 queries)**: `ask` **11 ms** (down from 14 ms), `query` **243 ms**.
- **Gate status**: `EVAL_GATE: PASS (ask: r@1=0.938 r@5=1.000 mrr=0.969; query: r@5=1.000 mrr=0.938)`.
- Full historical baseline and root-cause analysis: [evals/BASELINE.md](evals/BASELINE.md) and [trove.velofy.co/benchmarks/](https://trove.velofy.co/benchmarks/).

---

## Native Apps & Surfaces

Every Trove surface shares one SQLite WAL storage format, one 4-signal Hybrid RRF engine, and one Lamport delta sync protocol.

| Platform | Stack & Engine | Key Capabilities | Location |
|---|---|---|---|
| **macOS** | Swift 6 + SwiftUI + `TroveKit` + `trove-ffi` | HQ Studio workspace, interactive Graph Canvas, `MenuBarExtra` quick-capture, `Cmd+K` Spotlight recall, local `:7370` daemon, bundled `trove-mcp` | `apps/apple/TroveMac` |
| **iOS & iPadOS** | Swift 6 + SwiftUI + `TroveKit` + App Group | Adaptive iPhone/iPad UI, touch Graph Canvas, Profile Brain, `TroveShareExtension` Share Sheet, Siri `AppIntents`, offline Lamport sync | `apps/apple/TroveiOS` |
| **Android** | Kotlin + Jetpack Compose + Material 3 + JNI | `TroveNativeBridge` (`libtrove_ffi.so` via `cargo-ndk` + offline SQLite fallback), `MemoryGraphCanvas`, `ShareReceiverActivity` Share Sheet, sync client | `apps/android` |
| **Linux** | Rust `trove-desktop` + Tauri v2 | Embedded `trove-server` on loopback, XDG data dir, AppImage / `.deb` / `.rpm` packages | `crates/trove-desktop`, `apps/desktop` |
| **Windows** | Rust `trove-desktop` + Tauri v2 | Embedded `trove-server` on loopback, `%APPDATA%` vault, `.msi` / `.exe` (NSIS) installers | `crates/trove-desktop`, `apps/desktop` |
| **Web HQ Studio** | Zero-build ESM SPA + offline engine + `:7370` bridge | Interactive Memory Graph Canvas, Profile Brain, Hybrid Recall Workbench, Dreaming Studio, live local daemon sync | `site/app/` (also embedded in `trove serve`) |

---

## Repository Map

```text
trove/
├── Cargo.toml                     # Unified 12-crate Rust workspace
├── crates/
│   ├── trove-core/                # L0-L6 repo memory objects, freshness, patches, .trove/ store
│   ├── trove-memory/              # SQLite WAL, FTS5, 256-dim int8 vectors, graph, dreaming, profiles, sync
│   ├── trove-index/               # Tree-sitter AST indexer (Rust, Python, JS/TS, Go, Bash) & dep graph
│   ├── trove-retrieve/            # Hybrid RRF ask & cross-level budgeted query pipeline + eval harness
│   ├── trove-redact/              # Fail-closed secret & PII redaction boundary + .troveignore
│   ├── trove-ship/                # Sanitized developer handoff doc generator
│   ├── trove-tools/               # Installed CLI catalog (PATH, man pages, guarded --help)
│   ├── trove-mcp/                 # JSON-RPC 2.0 MCP server (stdio + HTTP) & SPEC.md
│   ├── trove-server/              # Axum HTTP server (127.0.0.1:7370), v1 + legacy APIs, embedded Studio
│   ├── trove-ffi/                 # Panic-safe C-ABI (cdylib/staticlib) + include/trove_ffi.h
│   ├── trove-desktop/             # Native Linux & Windows desktop shell around trove-server
│   └── trove-cli/                 # Unified `trove` binary + interactive REPL
├── apps/
│   ├── apple/
│   │   ├── Packages/TroveKit/     # Swift 6 SPM core (Models, FFIBridge, LocalHybridEngine, GraphLayout)
│   │   ├── TroveMac/              # Native macOS 14+ SwiftUI HQ Studio (XcodeGen project.yml)
│   │   └── TroveiOS/              # Native iOS 17+ / iPadOS SwiftUI app + ShareExtension
│   ├── android/                   # Native Kotlin + Jetpack Compose + JNI Android app
│   └── desktop/                   # Tauri v2 config & Linux/Windows packaging assets
├── site/                          # trove.velofy.co editorial landing site, HQ Studio (/app/), & tests
├── plugins/trove/                 # Claude Code plugin (skills, SessionStart/End hooks, scripts, MCP guides)
├── evals/                         # Retrieval fixture, 16 queries (queries.json), and BASELINE.md
└── docs/
    └── ARCHITECTURE.md            # Deep technical architecture reference
```

---

## Agent Plugin & MCP Setup

Trove exposes a standard Model Context Protocol (MCP) server over stdio (`trove mcp serve`) and loopback HTTP (`POST http://127.0.0.1:7370/api/mcp`), plus a Claude Code plugin with auto-loading skills and hooks.

### Claude Code

Register the MCP server:

```bash
claude mcp add trove -- trove mcp serve
```

Install the Trove plugin (skills + `SessionStart` / `SessionEnd` hooks) inside Claude Code:

```text
/plugin marketplace add anishfyi/trove
/plugin install trove@velofy-trove
/reload-plugins
/trove:init
/trove:index
```

### Dexter

Dexter discovers `trove` directly through its native `trove_query` integration or via MCP stdio (`trove mcp serve`). Inside any indexed repo, Dexter queries `.trove/` before broad file reads and respects Trove's token budget.

### Cursor

Add to `~/.cursor/mcp.json`:

```json
{
  "mcpServers": {
    "trove": {
      "command": "trove",
      "args": ["mcp", "serve"]
    }
  }
}
```

### Codex

Add to `~/.codex/config.toml`:

```toml
[mcp_servers.trove]
command = "trove"
args = ["mcp", "serve"]
```

### OpenCode

Add to your `opencode.json` under `mcp`:

```json
{
  "mcp": {
    "trove": {
      "type": "local",
      "command": ["trove", "mcp", "serve"],
      "enabled": true
    }
  }
}
```

### pi

```bash
pi mcp add trove -- trove mcp serve
```

More host notes live in [plugins/trove/mcp/README.md](plugins/trove/mcp/README.md) and the protocol specification in [crates/trove-mcp/SPEC.md](crates/trove-mcp/SPEC.md).

---

## Development & Verification

```bash
# Format, lint, and test the full Rust workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Run the retrieval evaluation gate
cargo test -p trove-retrieve --test eval -- --nocapture

# Run Swift 6 TroveKit tests (works on Linux & macOS)
cd apps/apple/Packages/TroveKit && swift test

# Run HQ Studio, memory graph, and fluid canvas tests
node --test site/tests/*.test.mjs

# Run plugin skill rendering tests
bash plugins/trove/tests/render.test.sh
```

---

## Documentation

- [System Architecture (`docs/ARCHITECTURE.md`)](docs/ARCHITECTURE.md)
- [Retrieval Baseline (`evals/BASELINE.md`)](evals/BASELINE.md)
- [MCP Server Specification (`crates/trove-mcp/SPEC.md`)](crates/trove-mcp/SPEC.md)
- [Contributing (`CONTRIBUTING.md`)](CONTRIBUTING.md)
- [Vision: Beyond Context Windows (`VISION.md`)](VISION.md)

---

Built by [anishfyi](https://github.com/anishfyi) at [Velofy](https://velofy.co/). Released under the [MIT License](LICENSE).
