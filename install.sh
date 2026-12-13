#!/usr/bin/env bash
set -euo pipefail
set +x
umask 077
if (( EUID != 0 )); then echo "Run with sudo bash"; exit 1; fi
[[ -d /run/systemd/system ]] || { echo "systemd is required"; exit 1; }
if ! command -v ffmpeg >/dev/null; then
    apt-get update
    env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends ffmpeg
fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
if grep -qx '__BINARY__' "$0"; then
  [[ $(uname -m) == x86_64 ]] || { echo "Use the source build for ARM"; exit 1; }
  sed '1,/^__BINARY__$/d' "$0" | base64 -d | gzip -dc > "$tmp/digiguard"
  echo "BINARY_SHA  $tmp/digiguard" | sha256sum --check -
else
  cp "$(dirname "$0")/target/release/digiguard" "$tmp/digiguard"
fi
chmod 700 "$tmp/digiguard"
read -r -s -p 'Telegram bot token: ' token </dev/tty
echo
[[ $token =~ ^[0-9]+:[A-Za-z0-9_-]+$ ]] || { echo 'Invalid token format'; exit 1; }
BOT_TOKEN="$token" "$tmp/digiguard" --check || { echo 'Check the token and network access to api.telegram.org'; exit 1; }
printf 'BOT_TOKEN=%s\n' "$token" > "$tmp/env"
unset token
cat > "$tmp/digiguard.service" <<'UNIT'
[Unit]
Description=DigiGuard Telegram moderation
After=network-online.target
Wants=network-online.target
StartLimitIntervalSec=0
[Service]
DynamicUser=yes
StateDirectory=digiguard
StateDirectoryMode=0700
WorkingDirectory=/var/lib/digiguard
EnvironmentFile=/etc/digiguard.env
ExecStart=/usr/local/bin/digiguard
Restart=always
RestartSec=8
UMask=0077
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
NoNewPrivileges=yes
[Install]
WantedBy=multi-user.target
UNIT
install -m 600 "$tmp/env" /etc/digiguard.env
install -Dm755 "$tmp/digiguard" /usr/local/bin/digiguard.new
mv -f /usr/local/bin/digiguard.new /usr/local/bin/digiguard
install -m644 "$tmp/digiguard.service" /etc/systemd/system/digiguard.service
systemctl daemon-reload
systemctl enable digiguard.service
systemctl restart digiguard.service
sleep 3
systemctl is-active --quiet digiguard.service || { journalctl -u digiguard -n 12 --no-pager; exit 1; }
echo 'DigiGuard active. Send /start to the bot.'
exit 0
