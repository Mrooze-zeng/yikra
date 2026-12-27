#!/bin/sh
set -euo pipefail

# Xcode Cloud post-clone script for Light Translator (Tauri v2 macOS Universal Build)
REPO_ROOT="${CI_PRIMARY_REPOSITORY_PATH:-$(cd "$(dirname "$0")/.." && pwd)}"
cd "$REPO_ROOT"

echo "=== [Xcode Cloud] Preparing environment for Light Translator ==="
echo "Repo root: $REPO_ROOT"

# Ensure Homebrew is on PATH (Apple Silicon & Intel runners)
if [ -x /opt/homebrew/bin/brew ]; then
  eval "$(/opt/homebrew/bin/brew shellenv)"
elif [ -x /usr/local/bin/brew ]; then
  eval "$(/usr/local/bin/brew shellenv)"
fi

# 1. Install Node.js 22 if missing
if ! command -v node >/dev/null 2>&1; then
  echo "Installing Node.js via Homebrew..."
  brew install node@22
  if [ -d /opt/homebrew/opt/node@22/bin ]; then
    export PATH="/opt/homebrew/opt/node@22/bin:$PATH"
  elif [ -d /usr/local/opt/node@22/bin ]; then
    export PATH="/usr/local/opt/node@22/bin:$PATH"
  fi
fi
echo "Node: $(node -v) / npm: $(npm -v)"

# 2. Install Rust toolchain & universal macOS targets if missing
if [ -f "$HOME/.cargo/env" ]; then
  # shellcheck disable=SC1091
  . "$HOME/.cargo/env"
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "Installing Rust via rustup..."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
  # shellcheck disable=SC1091
  . "$HOME/.cargo/env"
fi

rustup target add aarch64-apple-darwin x86_64-apple-darwin
echo "Rust: $(rustc --version)"
echo "Cargo: $(cargo --version)"

# 3. Install frontend dependencies
if [ -f package-lock.json ]; then
  npm ci
else
  npm install
fi

# 4. Build macOS Universal Tauri app + DMG
if [ "${SKIP_TAURI_BUILD:-0}" = "1" ]; then
  echo "SKIP_TAURI_BUILD=1, skipping Tauri build."
  exit 0
fi

TAURI_TARGET="${TAURI_TARGET:-universal-apple-darwin}"
TAURI_BUNDLES="${TAURI_BUNDLES:-app}"

# Xcode Cloud exports CI=TRUE (uppercase), which Tauri CLI (clap) rejects; normalize to lowercase.
export CI=true

TAURI_EXTRA_ARGS=""
if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  echo "TAURI_SIGNING_PRIVATE_KEY not set; disabling updater artifacts for this build."
  TAURI_EXTRA_ARGS='--config {"bundle":{"createUpdaterArtifacts":false}}'
fi

echo "=== [Xcode Cloud] Building Tauri app (target: $TAURI_TARGET, bundles: $TAURI_BUNDLES) ==="
if [ -n "$TAURI_EXTRA_ARGS" ]; then
  npm run tauri build -- --target "$TAURI_TARGET" --bundles "$TAURI_BUNDLES" --config '{"bundle":{"createUpdaterArtifacts":false}}'
else
  npm run tauri build -- --target "$TAURI_TARGET" --bundles "$TAURI_BUNDLES"
fi

# Package clean compressed DMG via hdiutil (avoids Finder AppleScript timeouts in headless CI)
APP_PATH="src-tauri/target/$TAURI_TARGET/release/bundle/macos/Light Translator.app"
DMG_DIR="src-tauri/target/$TAURI_TARGET/release/bundle/dmg"
VERSION="$(node -p "require('./package.json').version")"
if [ -d "$APP_PATH" ]; then
  STAGE_DIR="$(mktemp -d)"
  cp -R "$APP_PATH" "$STAGE_DIR/"
  ln -s /Applications "$STAGE_DIR/Applications"
  mkdir -p "$DMG_DIR"
  DMG_NAME="Light Translator_${VERSION}_universal.dmg"
  hdiutil create -volname "Light Translator" -srcfolder "$STAGE_DIR" -ov -format UDZO "$DMG_DIR/$DMG_NAME"
  rm -rf "$STAGE_DIR"
fi

echo "=== [Xcode Cloud] Build artifacts ==="
find "src-tauri/target/$TAURI_TARGET/release/bundle" -maxdepth 3 -print 2>/dev/null || true
