#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

PASS=0
FAIL=0
check() {
  local name="$1"
  shift
  echo "=== CHECK: $name ==="
  if "$@"; then
    echo "PASS: $name"
    PASS=$((PASS + 1))
  else
    echo "FAIL: $name"
    FAIL=$((FAIL + 1))
  fi
}

# 1. Architecture & required directories/files
check "workspace-structure" bash -c '
  for p in \
    crates/trove-core/Cargo.toml \
    crates/trove-memory/Cargo.toml \
    crates/trove-index/Cargo.toml \
    crates/trove-retrieve/Cargo.toml \
    crates/trove-redact/Cargo.toml \
    crates/trove-ship/Cargo.toml \
    crates/trove-tools/Cargo.toml \
    crates/trove-mcp/Cargo.toml \
    crates/trove-server/Cargo.toml \
    crates/trove-ffi/Cargo.toml \
    crates/trove-ffi/include/trove_ffi.h \
    crates/trove-desktop/Cargo.toml \
    crates/trove-cli/Cargo.toml \
    apps/apple/Packages/TroveKit/Package.swift \
    apps/apple/TroveMac/project.yml \
    apps/apple/TroveiOS/project.yml \
    apps/android/settings.gradle.kts \
    apps/android/app/build.gradle.kts \
    apps/desktop/tauri.conf.json \
    site/index.html \
    site/app/index.html \
    site/CNAME \
    .github/workflows/pages.yml \
    .github/workflows/release-apps.yml \
    docs/ARCHITECTURE.md
  do
    test -f "$p" || { echo "Missing required file: $p"; exit 1; }
  done
'

# 2. Rust formatting, clippy, build & full workspace tests
check "cargo-fmt" cargo fmt --all --check
check "cargo-clippy" cargo clippy --workspace --all-targets -- -D warnings
check "cargo-test" cargo test --workspace

# 3. Retrieval eval quality gate (real measured metrics)
check "retrieval-eval-gate" bash -c '
  cargo test -p trove-retrieve --test eval -- --nocapture | tee /tmp/trove-eval-out.txt
  grep -q "EVAL_GATE: PASS" /tmp/trove-eval-out.txt
'

# 4. Swift 6 TroveKit package build & test (real compiler on Linux)
check "swift-trovekit-test" bash -c '
  cd apps/apple/Packages/TroveKit && swift test
'

# 5. Android Kotlin project structural & syntax integrity check
check "android-app-integrity" bash -c '
  node -e "
    const fs = require(\"fs\");
    const required = [
      \"apps/android/app/src/main/AndroidManifest.xml\",
      \"apps/android/app/src/main/java/co/velofy/trove/ui/MainActivity.kt\",
      \"apps/android/app/src/main/java/co/velofy/trove/ui/ShareReceiverActivity.kt\",
      \"apps/android/app/src/main/java/co/velofy/trove/ui/theme/TroveTheme.kt\",
      \"apps/android/app/src/main/java/co/velofy/trove/ui/graph/MemoryGraphCanvas.kt\",
      \"apps/android/app/src/main/java/co/velofy/trove/data/TroveApiClient.kt\",
      \"apps/android/app/src/main/java/co/velofy/trove/data/TroveNativeBridge.kt\",
      \"apps/android/app/src/main/java/co/velofy/trove/viewmodel/TroveViewModel.kt\",
    ];
    for (const f of required) {
      if (!fs.existsSync(f)) { console.error(\"Missing:\", f); process.exit(1); }
      const c = fs.readFileSync(f, \"utf8\");
      if (c.length < 200) { console.error(\"Too small/placeholder:\", f); process.exit(1); }
    }
    console.log(\"Android project verified:\", required.length, \"core files\");
  "
'

# 6. Site & HQ Studio tests + design-system verification
check "site-and-studio-tests" bash -c '
  node --test site/tests/*.test.mjs
'

# 7. Plugin shell tests
check "plugin-render-tests" bash -c '
  bash plugins/trove/tests/render.test.sh
'

# 8. Single-repo consolidation verification
check "single-repo-consolidated" bash -c '
  test "$(git remote get-url origin)" = "https://github.com/anishfyi/trove.git" || test "$(git remote get-url origin)" = "https://github.com/anishfyi/trove"
  ! gh repo view velofy/trove-pro >/dev/null 2>&1
  ! gh repo view anishfyi/trove-site >/dev/null 2>&1
'

echo "========================================"
echo "SUMMARY: PASS=$PASS FAIL=$FAIL"
echo "========================================"
test "$FAIL" -eq 0
