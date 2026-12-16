#!/usr/bin/env bash
# Compiles GPUI's Direct3D 11 shaders for Windows release builds into
# packaging/windows/gpui-shaders/, where scripts/package/windows.sh points
# GPUI_SHADERS_DIR. Release builds made on Linux can't compile them: that
# needs fxc.exe from the Windows SDK. Run this from WSL on a Windows machine
# with the SDK installed whenever gpui_renderer_d3d11 changes in Cargo.lock.
# It uses the flags that crate's build.rs uses for release builds.
#   scripts/windows-shaders.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ROOT/packaging/windows/gpui-shaders"
VERSION=$(grep -A1 '^name = "gpui_renderer_d3d11"' "$ROOT/Cargo.lock" | sed -n 's/^version = "\(.*\)"/\1/p')
HLSL=$(ls -d "$ROOT"/.cache/cargo/registry/src/*/"gpui_renderer_d3d11-$VERSION"/src/shaders.hlsl \
           "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"gpui_renderer_d3d11-$VERSION"/src/shaders.hlsl 2>/dev/null | head -1)
[[ -n "$HLSL" ]] || { echo "gpui_renderer_d3d11 $VERSION not downloaded: run cargo fetch first" >&2; exit 1; }
FXC=$(ls "/mnt/c/Program Files (x86)/Windows Kits/10/bin/"10.*/x64/fxc.exe | sort -V | tail -1)
mkdir -p "$OUT"
# fxc.exe reads Windows paths; copy the source next to the output.
TMP=$(mktemp -d "$OUT/.hlsl.XXXX")
trap 'rm -rf "$TMP"' EXIT
cp "$HLSL" "$TMP/shaders.hlsl"
for module in quad opaque_quad shadow path_tile underline monochrome_sprite subpixel_sprite polychrome_sprite; do
    for stage in "vertex vs" "fragment ps"; do
        set -- $stage
        "$FXC" /nologo /T "${2}_4_1" /E "${module}_$1" /Fo "$(wslpath -w "$OUT/${module}_$2.cso")" /O3 \
            "$(wslpath -w "$TMP/shaders.hlsl")" >/dev/null
    done
done
echo "gpui_renderer_d3d11 $VERSION" > "$OUT/VERSION"
echo "-> ${OUT#$ROOT/}: $(ls "$OUT"/*.cso | wc -l) shaders"
