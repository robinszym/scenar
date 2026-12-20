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
(cd target/skill && rm -f scenar-skill.zip && zip -qr scenar-skill.zip scenar)
echo "$out, target/skill/scenar-skill.zip"
