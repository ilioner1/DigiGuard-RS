#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
bin=target/x86_64-unknown-linux-musl/release/digiguard
hash=$(sha256sum "$bin" | cut -d' ' -f1)
{
 sed "s/BINARY_SHA/$hash/" install.sh
 echo '__BINARY__'
 gzip -n -c "$bin" | base64
} > DigiGuard.sh
