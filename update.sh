#!/usr/bin/env bash
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
if (( EUID == 0 )); then root=(); else root=(sudo); fi
"${root[@]}" test -s /etc/digiguard.env || { echo 'Missing /etc/digiguard.env. Run install.sh for first installation.'; exit 1; }
if ! command -v ffmpeg >/dev/null; then
    "${root[@]}" apt-get update
    "${root[@]}" env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends ffmpeg
fi
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
git clone --depth 1 https://github.com/ilioner1/DigiGuard-RS.git "$dir/src"
cd "$dir/src"
cargo test --release --locked
cargo build --release --locked
"${root[@]}" bash -s -- "$dir/src/target/release/digiguard" <<'ROOT'
set -euo pipefail
bin=/usr/local/bin/digiguard
exec 9>/run/digiguard-update.lock
flock -n 9 || exit 1
cp -p "$bin" "$bin.previous"
install -m755 "$1" "$bin.new"
mv -f "$bin.new" "$bin"
if systemctl restart digiguard && sleep 9 && systemctl is-active --quiet digiguard; then
    echo 'DigiGuard updated. Send /ping in your group.'
else
    mv -f "$bin.previous" "$bin"
    systemctl restart digiguard
    echo 'Update failed. Previous binary restored.' >&2
    exit 1
fi
ROOT
