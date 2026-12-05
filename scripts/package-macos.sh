#!/usr/bin/env bash
set -euo pipefail

# Build LabelApp.app (and optionally a .dmg) from one or two release binaries.
# Usage:
#   scripts/package-macos.sh bundle --version 0.1.0 --binary target/release/labelapp [--sign-identity "..."] [--out-dir dist]
#   scripts/package-macos.sh bundle --version 0.1.0 --arm64-binary ... --x86_64-binary ... [--sign-identity "..."] [--out-dir dist]
#   scripts/package-macos.sh dmg    --version 0.1.0 --app dist/LabelApp.app [--sign-identity "..."] [--out-dir dist]

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MODE="${1:-}"
if [ -z "$MODE" ]; then
  echo "Usage: $0 <bundle|dmg> [options]" >&2
  exit 2
fi
shift

VERSION=""
BINARY=""
ARM64_BINARY=""
X86_64_BINARY=""
APP_PATH=""
OUT_DIR="$ROOT_DIR/dist"
SIGN_IDENTITY="-"

while [ $# -gt 0 ]; do
  case "$1" in
    --version)        VERSION="${2:-}"; shift 2 ;;
    --binary)         BINARY="${2:-}"; shift 2 ;;
    --arm64-binary)   ARM64_BINARY="${2:-}"; shift 2 ;;
    --x86_64-binary)  X86_64_BINARY="${2:-}"; shift 2 ;;
    --app)            APP_PATH="${2:-}"; shift 2 ;;
    --out-dir)        OUT_DIR="${2:-}"; shift 2 ;;
    --sign-identity)  SIGN_IDENTITY="${2:--}"; shift 2 ;;
    *)
      echo "Unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

if [ -z "$VERSION" ]; then
  echo "--version is required" >&2
  exit 2
fi
VERSION="${VERSION#v}"
BUNDLE_VERSION="${VERSION%%-*}"
if [[ ! "$BUNDLE_VERSION" =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
  BUNDLE_VERSION="0.0.0"
fi

mkdir -p "$OUT_DIR"

case "$MODE" in
  bundle)
    APP_DIR="$OUT_DIR/LabelApp.app"
    CONTENTS_DIR="$APP_DIR/Contents"
    MACOS_DIR="$CONTENTS_DIR/MacOS"
    RESOURCES_DIR="$CONTENTS_DIR/Resources"

    rm -rf "$APP_DIR"
    mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"

    if [ -n "$ARM64_BINARY" ] && [ -n "$X86_64_BINARY" ]; then
      lipo -create -output "$MACOS_DIR/labelapp" "$ARM64_BINARY" "$X86_64_BINARY"
    elif [ -n "$BINARY" ]; then
      cp "$BINARY" "$MACOS_DIR/labelapp"
    else
      echo "Provide --binary or both --arm64-binary and --x86_64-binary" >&2
      exit 2
    fi
    chmod 0755 "$MACOS_DIR/labelapp"

    sed -e "s|__SHORT_VERSION__|$VERSION|g" \
        -e "s|__BUNDLE_VERSION__|$BUNDLE_VERSION|g" \
        "$ROOT_DIR/macos/Info.plist" > "$CONTENTS_DIR/Info.plist"
    plutil -lint "$CONTENTS_DIR/Info.plist"
    printf 'APPL????' > "$CONTENTS_DIR/PkgInfo"

    if [ -d "$ROOT_DIR/macos/LabelApp.icon" ]; then
      ICON_PARTIAL_PLIST="$(mktemp "${TMPDIR:-/tmp}/labelapp-icon-plist.XXXXXX.plist")"
      xcrun actool "$ROOT_DIR/macos/LabelApp.icon" \
        --compile "$RESOURCES_DIR" \
        --platform macosx \
        --minimum-deployment-target 13.0 \
        --app-icon LabelApp \
        --output-partial-info-plist "$ICON_PARTIAL_PLIST" \
        --warnings --errors --output-format human-readable-text
      rm -f "$ICON_PARTIAL_PLIST"
    fi

    if [ -n "$SIGN_IDENTITY" ] && [ "$SIGN_IDENTITY" != "-" ]; then
      codesign --force --deep --options runtime --timestamp --sign "$SIGN_IDENTITY" "$APP_DIR"
    else
      codesign --force --deep --sign - "$APP_DIR"
    fi
    codesign --verify --deep --strict --verbose=2 "$APP_DIR"
    echo "Bundled $APP_DIR"
    ;;

  dmg)
    APP_PATH="${APP_PATH:-$OUT_DIR/LabelApp.app}"
    if [ ! -d "$APP_PATH" ]; then
      echo "App bundle not found: $APP_PATH" >&2
      exit 2
    fi

    DMG_PATH="$OUT_DIR/LabelApp-${VERSION}.dmg"
    STAGE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/labelapp-dmg.XXXXXX")"
    trap 'rm -rf "$STAGE_DIR"' EXIT

    ditto "$APP_PATH" "$STAGE_DIR/LabelApp.app"
    ln -s /Applications "$STAGE_DIR/Applications"

    rm -f "$DMG_PATH"
    hdiutil create \
      -volname "LabelApp" \
      -srcfolder "$STAGE_DIR" \
      -ov \
      -format UDZO \
      "$DMG_PATH"

    if [ -n "$SIGN_IDENTITY" ] && [ "$SIGN_IDENTITY" != "-" ]; then
      codesign --force --timestamp --sign "$SIGN_IDENTITY" "$DMG_PATH"
      codesign --verify --strict --verbose=2 "$DMG_PATH"
    fi

    (
      cd "$OUT_DIR"
      shasum -a 256 "$(basename "$DMG_PATH")" > "$(basename "$DMG_PATH").sha256"
    )
    echo "Created $DMG_PATH"
    ;;

  *)
    echo "Unknown mode: $MODE (expected bundle or dmg)" >&2
    exit 2
    ;;
esac
