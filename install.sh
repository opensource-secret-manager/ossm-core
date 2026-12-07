#!/bin/sh
set -eu
repo=${OSSM_REPO:-opensource-secret-manager/ossm-core}
version=${OSSM_VERSION:-}
if [ -z "$version" ]; then
    release_url=$(curl -fsSL -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest")
    version=${release_url##*/}
fi
printf '%s\n' "$version" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || { echo 'Invalid release version' >&2; exit 1; }
case "$(uname -s):$(uname -m)" in
    Darwin:arm64) asset=ossm-macos-arm64 ;;
    Darwin:x86_64) asset=ossm-macos-x64 ;;
    Linux:x86_64) asset=ossm-linux-x64 ;;
    *) echo 'Supported: macOS arm64/x64 and Linux x64 (glibc 2.35+).' >&2; exit 1 ;;
esac
dir=${OSSM_BIN_DIR:-"$HOME/.local/bin"}
mkdir -p "$dir"
tmp=$(mktemp -d "$dir/.ossm-install.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
base="https://github.com/$repo/releases/download/$version"
echo "Downloading OSSM $version ($asset) ..."
curl -fsSL "$base/$asset" -o "$tmp/ossm"
curl -fsSL "$base/$asset.sha256" -o "$tmp/checksum"
expected=$(awk 'NR == 1 {print $1}' "$tmp/checksum")
printf '%s\n' "$expected" | grep -Eq '^[0-9a-fA-F]{64}$' || { echo 'Invalid SHA256 checksum file' >&2; exit 1; }
if command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum "$tmp/ossm" | awk '{print $1}')
else
    actual=$(shasum -a 256 "$tmp/ossm" | awk '{print $1}')
fi
expected=$(printf '%s' "$expected" | tr 'A-F' 'a-f')
[ "$expected" = "$actual" ] || { echo 'SHA256 mismatch; existing installation preserved' >&2; exit 1; }
chmod 755 "$tmp/ossm"
"$tmp/ossm" --version
mv -f "$tmp/ossm" "$dir/ossm"
echo "Installed to $dir/ossm"
case ":$PATH:" in
    *":$dir:"*) ;;
    *) printf 'Add this directory to PATH in your shell profile: %s\n' "$dir" ;;
esac