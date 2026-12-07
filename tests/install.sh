#!/bin/sh
set -eu
installer=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)/install.sh
test_root=$(mktemp -d)
trap 'rm -rf "$test_root"' EXIT HUP INT TERM
mkdir -p "$test_root/tools" "$test_root/bin" "$test_root/fixture"
cat > "$test_root/fixture/ossm" <<'EOF'
#!/bin/sh
echo 'ossm 0.2.0'
EOF
if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$test_root/fixture/ossm" > "$test_root/fixture/checksum"
else
    shasum -a 256 "$test_root/fixture/ossm" > "$test_root/fixture/checksum"
fi
cat > "$test_root/tools/uname" <<'EOF'
#!/bin/sh
case "$1" in -s) echo "$TEST_OS" ;; -m) echo "$TEST_ARCH" ;; esac
EOF
cat > "$test_root/tools/curl" <<'EOF'
#!/bin/sh
set -eu
url=$2
[ "$3" = '-o' ]
case "$url" in
    */releases/download/v0.2.0/*) ;;
    *) exit 9 ;;
esac
if [ "$TEST_MODE" = network ]; then exit 22; fi
case "$url" in
    */"$TEST_ASSET".sha256)
        if [ "$TEST_MODE" = corrupt ]; then printf '%064d  ossm\n' 0 > "$4"; else cp "$TEST_FIXTURE/checksum" "$4"; fi ;;
    */"$TEST_ASSET") cp "$TEST_FIXTURE/ossm" "$4" ;;
    *) exit 10 ;;
esac
EOF
chmod +x "$test_root/tools/"*
export PATH="$test_root/tools:$PATH"
export OSSM_VERSION=v0.2.0 OSSM_REPO=example/test OSSM_BIN_DIR="$test_root/bin" TEST_FIXTURE="$test_root/fixture"
for platform in Darwin:arm64:ossm-macos-arm64 Darwin:x86_64:ossm-macos-x64 Linux:x86_64:ossm-linux-x64; do
    TEST_OS=${platform%%:*}; rest=${platform#*:}; TEST_ARCH=${rest%%:*}; TEST_ASSET=${rest#*:}
    export TEST_OS TEST_ARCH TEST_ASSET
    for TEST_MODE in corrupt network valid; do
        export TEST_MODE
        printf 'old binary' > "$OSSM_BIN_DIR/ossm"
        if sh "$installer"; then
            [ "$TEST_MODE" = valid ]
            cmp "$TEST_FIXTURE/ossm" "$OSSM_BIN_DIR/ossm"
        else
            [ "$TEST_MODE" != valid ]
            [ "$(cat "$OSSM_BIN_DIR/ossm")" = 'old binary' ]
        fi
        echo "PASS: $platform $TEST_MODE"
    done
done
