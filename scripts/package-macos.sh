#!/usr/bin/env bash
# Package already-built macOS binaries into DroidNest.app bundles + archives.
# Normally called by build-macos.sh; can also run standalone on a Mac after
#   cargo build --release --target aarch64-apple-darwin
#   cargo build --release --target x86_64-apple-darwin
#
# Output (dist/macos/):
#   DroidNest-<version>-macos-arm64.zip / .tar.gz     (contains DroidNest.app)
#   DroidNest-<version>-macos-x86_64.zip / .tar.gz
#   DroidNest-<version>-macos-universal.zip / .tar.gz (only if both arches built)
#
# Signing is env-gated (see build-macos.sh header):
#   SIGN_IDENTITY unset  -> ad-hoc signature (runs locally; Gatekeeper will
#                           still warn/block on other people's Macs)
#   SIGN_IDENTITY set    -> Developer ID + hardened runtime + timestamp
#   NOTARIZE=1           -> also submit to Apple notary service and staple
#                           (requires SIGN_IDENTITY + notary credentials)
#
# NOTE: runtime.zip (the ~1.36 GB Android runtime) is NOT bundled. The
# current runtime contains Windows QEMU binaries; a macOS runtime package
# has to be built separately before the app is actually usable on a Mac.
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT="$(pwd)"

if [ "$(uname -s)" != "Darwin" ]; then
  echo "error: packaging must run on macOS (needs sips/iconutil/lipo/codesign/ditto)." >&2
  exit 1
fi

VERSION="${VERSION:-$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -n1)}"
[ -n "$VERSION" ] || { echo "error: could not parse version from Cargo.toml" >&2; exit 1; }
BUNDLE_ID="${BUNDLE_ID:-io.github.sayyidlan.droidnest}"
DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"
ARCHS="${ARCHS:-aarch64 x86_64}"
OUT="$ROOT/dist/macos"
mkdir -p "$OUT"

# --- Icon: assets/logo.png (512x512) -> AppIcon.icns -------------------------
# logo.png is 512px, so the largest honest slot is 512x512 (and 256@2x).
# We do not upscale to a fake 1024px icon_512x512@2x; supply a 1024px
# source later if a sharper Retina icon is wanted.
ICON_ICNS=""
LOGO_PNG="assets/logo.png"
if [ ! -f "$LOGO_PNG" ] && [ -f src/assets_data/logo.b64 ]; then
  LOGO_PNG="$(mktemp -d)/logo.png"
  python3 -c "import base64,gzip,sys; open(sys.argv[1],'wb').write(gzip.decompress(base64.b64decode(open('src/assets_data/logo.b64').read())))" "$LOGO_PNG"
fi
if [ -f "$LOGO_PNG" ]; then
  ICONSET="$(mktemp -d)/AppIcon.iconset"
  mkdir -p "$ICONSET"
  for size in 16 32 64 128 256 512; do
    sips -z "$size" "$size" "$LOGO_PNG" \
      --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  done
  for size in 16 32 128 256; do
    double=$((size * 2))
    sips -z "$double" "$double" "$LOGO_PNG" \
      --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
  done
  ICON_ICNS="$OUT/AppIcon.icns"
  iconutil -c icns "$ICONSET" -o "$ICON_ICNS"
  echo "==> Icon: $ICON_ICNS (from assets/logo.png)"
else
  echo "warning: assets/logo.png missing, bundle will have no icon" >&2
fi

make_bundle() {
  # $1 = label (arm64|x86_64|universal), $2 = binary path
  local label="$1" bin="$2"
  local app="$OUT/$label/DroidNest.app"
  rm -rf "$OUT/$label"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$bin" "$app/Contents/MacOS/DroidNest"
  chmod +x "$app/Contents/MacOS/DroidNest"
  [ -n "$ICON_ICNS" ] && cp "$ICON_ICNS" "$app/Contents/Resources/AppIcon.icns"

  cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key><string>DroidNest</string>
	<key>CFBundleDisplayName</key><string>DroidNest</string>
	<key>CFBundleExecutable</key><string>DroidNest</string>
	<key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
	<key>CFBundleVersion</key><string>$VERSION</string>
	<key>CFBundleShortVersionString</key><string>$VERSION</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleIconFile</key><string>AppIcon</string>
	<key>LSMinimumSystemVersion</key><string>$DEPLOYMENT_TARGET</string>
	<key>NSPrincipalClass</key><string>NSApplication</string>
	<key>NSHighResolutionCapable</key><true/>
	<key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
	<key>NSHumanReadableCopyright</key><string>DroidNest contributors, MIT license</string>
</dict>
</plist>
PLIST
  plutil -lint "$app/Contents/Info.plist" >/dev/null

  # --- Signing (env-gated) ---------------------------------------------------
  if [ -n "${SIGN_IDENTITY:-}" ]; then
    echo "==> codesign ($label) with Developer ID: $SIGN_IDENTITY"
    codesign_args=(--force --options runtime --timestamp --sign "$SIGN_IDENTITY")
    [ -n "${ENTITLEMENTS:-}" ] && codesign_args+=(--entitlements "$ENTITLEMENTS")
    codesign "${codesign_args[@]}" "$app"
  else
    echo "==> codesign ($label) ad-hoc (no SIGN_IDENTITY; not distributable)"
    codesign --force --sign - "$app"
  fi
  codesign --verify --strict "$app"

  # --- Notarization (env-gated, off by default) ------------------------------
  if [ "${NOTARIZE:-0}" = "1" ]; then
    [ -n "${SIGN_IDENTITY:-}" ] || {
      echo "error: NOTARIZE=1 requires SIGN_IDENTITY (Developer ID)" >&2; exit 1; }
    local nz_zip="$OUT/.notarize-$label.zip"
    ditto -c -k --keepParent "$app" "$nz_zip"
    echo "==> Submitting $label to Apple notary service (waits for result)"
    if [ -n "${NOTARY_PROFILE:-}" ]; then
      xcrun notarytool submit "$nz_zip" --keychain-profile "$NOTARY_PROFILE" --wait
    elif [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then
      xcrun notarytool submit "$nz_zip" --apple-id "$APPLE_ID" \
        --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD" --wait
    else
      echo "error: NOTARIZE=1 needs NOTARY_PROFILE or APPLE_ID+APPLE_TEAM_ID+APPLE_APP_PASSWORD" >&2
      exit 1
    fi
    xcrun stapler staple "$app"
    rm -f "$nz_zip"
  fi

  # --- Archives ---------------------------------------------------------------
  local base="DroidNest-$VERSION-macos-$label"
  (cd "$OUT/$label" && ditto -c -k --keepParent DroidNest.app "$OUT/$base.zip")
  tar -czf "$OUT/$base.tar.gz" -C "$OUT/$label" DroidNest.app
  echo "==> $OUT/$base.zip"
  echo "==> $OUT/$base.tar.gz"
}

built=()
for arch in $ARCHS; do
  case "$arch" in
    aarch64|arm64) target="aarch64-apple-darwin"; label="arm64" ;;
    x86_64)        target="x86_64-apple-darwin";  label="x86_64" ;;
    *) echo "error: unknown arch '$arch'" >&2; exit 1 ;;
  esac
  bin="target/$target/release/DroidNest"
  [ -x "$bin" ] || { echo "error: $bin missing; build first (scripts/build-macos.sh)" >&2; exit 1; }
  make_bundle "$label" "$bin"
  built+=("$label")
done

# Universal binary when both arches are present.
if [ "${#built[@]}" -eq 2 ]; then
  universal_bin="$OUT/.DroidNest-universal"
  lipo -create \
    target/aarch64-apple-darwin/release/DroidNest \
    target/x86_64-apple-darwin/release/DroidNest \
    -output "$universal_bin"
  lipo -info "$universal_bin"
  make_bundle "universal" "$universal_bin"
  rm -f "$universal_bin"
fi

echo "==> Done. Artifacts in $OUT"
ls -lh "$OUT"/*.zip "$OUT"/*.tar.gz 2>/dev/null || true
if [ -z "${SIGN_IDENTITY:-}" ]; then
  echo "note: ad-hoc signed only. Other Macs will hit Gatekeeper; users must"
  echo "      right-click > Open, or clear quarantine:"
  echo "      xattr -dr com.apple.quarantine /Applications/DroidNest.app"
fi
