#!/usr/bin/env bash
set -euo pipefail

APP_DIR="${APP_DIR:-/opt/pulse}"

if [ -f "$HOME/.cargo/env" ]; then
    source "$HOME/.cargo/env"
fi

cd "$APP_DIR"

if [ ! -f .env ]; then
    echo "Missing $APP_DIR/.env. Copy .env.example to .env and configure APP_KEY, APP_URL, PULSE_ALLOWED_EMAILS, and VAPID keys first." >&2
    exit 1
fi

npm ci
npm run build
cargo build --release

./target/release/pulse migrate --force

sudo cp deploy/exe.dev/Caddyfile /etc/caddy/Caddyfile
sudo caddy validate --adapter caddyfile --config /etc/caddy/Caddyfile
sudo cp deploy/exe.dev/pulse-reverb.service /etc/systemd/system/pulse-reverb.service
sudo cp deploy/exe.dev/pulse-web.service /etc/systemd/system/pulse-web.service
sudo cp deploy/exe.dev/pulse-worker.service /etc/systemd/system/pulse-worker.service
sudo cp deploy/exe.dev/pulse-scheduler.service /etc/systemd/system/pulse-scheduler.service
sudo cp deploy/exe.dev/pulse-scheduler.timer /etc/systemd/system/pulse-scheduler.timer

sudo systemctl daemon-reload
sudo systemctl enable --now pulse-reverb.service pulse-web.service pulse-worker.service pulse-scheduler.timer caddy.service
sudo systemctl restart pulse-reverb.service pulse-web.service pulse-worker.service caddy.service
