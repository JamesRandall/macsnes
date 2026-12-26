#!/bin/sh
# Builds the Rust core as build/lib/libsnes.a (and macsnes-cli).
#   scripts/build-core.sh              this Mac's architecture
#   PROFILE=quick scripts/build-core.sh  the same, in seconds, and a little slower to run
#   UNIVERSAL=1 scripts/build-core.sh  Apple silicon and Intel
set -e
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=26.0
mkdir -p build/lib build/bin
if [ -n "$UNIVERSAL" ]; then
    for t in aarch64-apple-darwin x86_64-apple-darwin; do cargo build --release --target $t -p snes-ffi -p macsnes-cli; done
    lipo -create target/aarch64-apple-darwin/release/libsnes.a target/x86_64-apple-darwin/release/libsnes.a -output build/lib/libsnes.new
    lipo -create target/aarch64-apple-darwin/release/macsnes-cli target/x86_64-apple-darwin/release/macsnes-cli -output build/bin/macsnes-cli
else
    PROFILE=${PROFILE:-release}
    cargo build --profile "$PROFILE" -p snes-ffi -p macsnes-cli
    cp "target/$PROFILE/libsnes.a" build/lib/libsnes.new
    cp "target/$PROFILE/macsnes-cli" build/bin/
fi
# SwiftPM doesn't notice when a library it links changes, so make it link again.
if cmp -s build/lib/libsnes.new build/lib/libsnes.a; then
    rm build/lib/libsnes.new
else
    mv build/lib/libsnes.new build/lib/libsnes.a
    rm -f .build/out/Products/*/MacSNES .build/out/Products/*/macsnes-mcp
    rm -rf .build/out/Products/*/*.xctest
fi
