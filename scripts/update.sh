#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
REPO_DIR="${DOTODO_REPO_DIR:-$HOME/DoToDo}"

echo "==> [1/5] Resetting tracked drift and pulling latest main..."
cd "$REPO_DIR"
git checkout -- .
git pull --ff-only

echo "==> [2/5] Building dotodo-server (release)..."
cd "$REPO_DIR/DoToDo-server"
cargo build --release

echo "==> [3/5] Building dotodo-web-host and dotodo-web-app (release)..."
cd "$REPO_DIR/DoToDo-web"
cargo build --release -p dotodo-web-host
cd "$REPO_DIR/DoToDo-web/app"
trunk build --release

echo "==> [4/5] Keeping git working tree clean..."
cd "$REPO_DIR"
git checkout -- .

echo "==> [5/5] Restarting systemd services and verifying..."
sudo systemctl restart dotodo-server dotodo-web
sleep 1
curl -fsS http://127.0.0.1:8081/api/v1/readyz >/dev/null
curl -fsS http://127.0.0.1:8080/config.json >/dev/null
echo "Update complete! Services are healthy."
git status -s
