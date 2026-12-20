#!/bin/sh
# Assembles the installable skill in target/skill/scenar, and its zip: the
# SKILL.md and scripts, the built site, and the binaries for this machine.
set -e
cd "$(dirname "$0")/.."
out=target/skill/scenar
rm -rf "$out" && mkdir -p "$out"
cp -R skill/scenar/. "$out"
trunk build --release --dist "$out/site"
cargo build --release -p scenar-server -p scenar-cli
bin="$out/bin/$(uname -s)-$(uname -m)"
mkdir -p "$bin"
cp target/release/scenar-server target/release/scenar "$bin"
# Binaries for other machines, if built: target/skill-extra/<uname -s>-<uname -m>/, such as the
# static Linux command, made on a Linux x86_64 machine by
#   docker run --rm -v "$PWD":/src -w /src rust:1 sh -c 'rustup target add x86_64-unknown-linux-musl &&
#     cargo build --release -p scenar-cli --target x86_64-unknown-linux-musl'
[ -d target/skill-extra ] && cp -R target/skill-extra/. "$out/bin/"
(cd target/skill && rm -f scenar-skill.zip && zip -qr scenar-skill.zip scenar)
echo "$out, target/skill/scenar-skill.zip"
