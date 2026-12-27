#!/usr/bin/env bash
# Builds the Linux release: a static rendermind program and the player beside it.
# Usage: tools/package.sh <Godot 4.8 Linux release template>
# The template is "templates/linux_release.x86_64" in Godot's official export template archive.
# Needs the Godot 4.8 editor as "godot" and the Rust target x86_64-unknown-linux-musl.
set -euo pipefail
cd "$(dirname "$0")/.."
template=$(realpath "${1:?path of the Godot release template}")
target=x86_64-unknown-linux-musl
version=$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[] | select(.name == "cli") | .version')
out=dist/rendermind
rm -rf "$out"
mkdir -p "$out/player" "$out/licenses"
cargo build --release --locked --target "$target" -p cli
install -m755 "target/$target/release/rendermind" "$out/rendermind"
install -m755 "$template" "$out/player/rm-player"
godot --headless --path player --export-pack Linux "$PWD/$out/player/rm-player.pck" >/dev/null 2>&1
[ -s "$out/player/rm-player.pck" ] || { echo "the player was not packed" >&2; exit 1; }
cp -R examples "$out/examples"
cp LICENSE README.md "$out/"
cp third_party/* "$out/licenses/"
name="rendermind-$version-linux-x86_64.tar.xz"
tar -C dist -c rendermind | xz -T0 -9 >"dist/$name"
(cd dist && sha256sum "$name" >"$name.sha256")
ls -la "dist/$name"
