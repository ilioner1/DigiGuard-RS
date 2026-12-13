#!/usr/bin/env bash
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
if (( EUID == 0 )); then root=(); else root=(sudo); fi
"${root[@]}" test -s /etc/digiguard.env || { echo 'Missing /etc/digiguard.env. Run install.sh for first installation.'; exit 1; }
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
packages=()
for tool in ffmpeg curl git; do
    if ! command -v "$tool" >/dev/null; then packages+=("$tool"); fi
done
if ! command -v cc >/dev/null || ! command -v make >/dev/null; then packages+=(build-essential); fi
if [[ ! -s /etc/ssl/certs/ca-certificates.crt ]]; then packages+=(ca-certificates); fi
if (( ${#packages[@]} )); then
    "${root[@]}" apt-get update
    "${root[@]}" env NEEDRESTART_MODE=l DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "${packages[@]}"
fi
rust_ready() {
    local tool version
    for tool in cargo rustc; do
        version=$("$tool" --version 2>/dev/null) || return 1
        [[ "$version" =~ ^[a-z]+[[:space:]]+1\.([0-9]+)\. ]] || return 1
        (( BASH_REMATCH[1] >= 89 )) || return 1
    done
}
if ! rust_ready; then
    echo 'Preparing Rust and Cargo 1.89.0 ...'
    if ! command -v rustup >/dev/null; then
        curl --proto '=https' --tlsv1.2 -fsSL --retry 3 https://sh.rustup.rs -o "$dir/rustup.sh"
        sh "$dir/rustup.sh" -y --profile minimal --no-modify-path --default-toolchain 1.89.0
    else
        rustup toolchain install 1.89.0 --profile minimal
    fi
    export RUSTUP_TOOLCHAIN=1.89.0
    export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
    hash -r
    rust_ready || { echo 'Rust setup failed. Existing service unchanged.' >&2; exit 1; }
fi
cargo --version
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"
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
