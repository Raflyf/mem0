#!/usr/bin/env bash
# Prepares the self-hosted Mem0 stack on a fresh Linux VPS (Debian/Ubuntu).
#
# What it does:
#   1. Clones mem0ai/mem0 at the pinned commit and applies patches/mem0-selfhosted-custom.patch.
#   2. Copies Docker Compose / Dockerfile / llm_proxy.py into the official stack folder.
#   3. Creates a Python venv for the compatibility gateway and installs requirements.
#   4. Installs the systemd unit for the gateway.
#   5. With START=1, builds/starts the Docker stack and the gateway service.
#
# Usage:
#   sudo bash scripts/setup-vps.sh          # prepare files and print next steps
#   sudo START=1 bash scripts/setup-vps.sh  # prepare + start
set -euo pipefail

ROOT_DIR="${MEM0_ROOT:-/opt/mem0}"
OFFICIAL_DIR="$ROOT_DIR/official"
UPSTREAM_URL="${MEM0_UPSTREAM_REPO:-https://github.com/mem0ai/mem0.git}"
UPSTREAM_COMMIT="${MEM0_UPSTREAM_COMMIT:-94c3fe9}"
SERVICE_USER="${MEM0_USER:-mem0}"
START="${START:-0}"
REPO_SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

log() { printf '[mem0-setup] %s\n' "$*"; }
die() { printf '[mem0-setup] ERROR: %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "run as root (sudo)"
command -v git >/dev/null || die "git is required"
command -v python3 >/dev/null || die "python3 is required"
command -v docker >/dev/null || die "docker is required"
docker compose version >/dev/null 2>&1 || die "docker compose plugin is required"

if ! id -u "$SERVICE_USER" >/dev/null 2>&1; then
  useradd --system --create-home --shell /bin/bash "$SERVICE_USER"
  log "created system user $SERVICE_USER"
fi

install -d -o "$SERVICE_USER" -g "$SERVICE_USER" "$OFFICIAL_DIR" "$OFFICIAL_DIR/history"
install -d "$ROOT_DIR"

# 1. Upstream base + local patch
if [ ! -d "$OFFICIAL_DIR/repo/.git" ]; then
  log "cloning mem0ai/mem0"
  git clone --filter=blob:none "$UPSTREAM_URL" "$OFFICIAL_DIR/repo"
fi
git -C "$OFFICIAL_DIR/repo" fetch --depth 1 origin "$UPSTREAM_COMMIT" >/dev/null 2>&1 || true
git -C "$OFFICIAL_DIR/repo" checkout --detach "$UPSTREAM_COMMIT"
if git -C "$OFFICIAL_DIR/repo" apply --reverse --check "$REPO_SRC/patches/mem0-selfhosted-custom.patch" >/dev/null 2>&1; then
  log "dashboard/server patch already applied"
elif git -C "$OFFICIAL_DIR/repo" apply --check "$REPO_SRC/patches/mem0-selfhosted-custom.patch" >/dev/null 2>&1; then
  git -C "$OFFICIAL_DIR/repo" apply "$REPO_SRC/patches/mem0-selfhosted-custom.patch"
  log "applied local patch on top of $UPSTREAM_COMMIT"
else
  die "patches/mem0-selfhosted-custom.patch does not apply cleanly on $UPSTREAM_COMMIT"
fi

# 2. Compose stack files
cp "$REPO_SRC/deploy/Dockerfile" "$OFFICIAL_DIR/Dockerfile"
cp "$REPO_SRC/deploy/docker-compose.yml" "$OFFICIAL_DIR/docker-compose.yml"
cp "$REPO_SRC/gateway/llm_proxy.py" "$OFFICIAL_DIR/llm_proxy.py"
if [ ! -f "$OFFICIAL_DIR/.env" ]; then
  cp "$REPO_SRC/deploy/official.env.example" "$OFFICIAL_DIR/.env"
  chmod 600 "$OFFICIAL_DIR/.env"
  log "created $OFFICIAL_DIR/.env (fill in secrets)"
fi

# 3. Gateway virtualenv
cp "$REPO_SRC/gateway/server.py" "$ROOT_DIR/server.py"
cp "$REPO_SRC/gateway/requirements.txt" "$ROOT_DIR/requirements.txt"
rm -rf "$ROOT_DIR/mem0_ext.tmp"
cp -r "$REPO_SRC/gateway/mem0_ext" "$ROOT_DIR/mem0_ext.tmp"
if [ -d "$ROOT_DIR/mem0_ext" ]; then
  mv "$ROOT_DIR/mem0_ext" "$ROOT_DIR/mem0_ext.prev.$(date +%s)"
fi
mv "$ROOT_DIR/mem0_ext.tmp" "$ROOT_DIR/mem0_ext"
install -d -o "$SERVICE_USER" -g "$SERVICE_USER" -m 700 /data/mem0/extensions "$ROOT_DIR/extensions"
if [ ! -x "$ROOT_DIR/venv/bin/python" ]; then
  python3 -m venv "$ROOT_DIR/venv"
fi
"$ROOT_DIR/venv/bin/pip" install --quiet --upgrade pip
"$ROOT_DIR/venv/bin/pip" install --quiet -r "$ROOT_DIR/requirements.txt"
if [ ! -f "$ROOT_DIR/gateway.env" ]; then
  cp "$REPO_SRC/gateway/.env.example" "$ROOT_DIR/gateway.env"
  chmod 600 "$ROOT_DIR/gateway.env"
  log "created $ROOT_DIR/gateway.env (fill in secrets)"
fi
chown -R "$SERVICE_USER":"$SERVICE_USER" "$ROOT_DIR/extensions" "$OFFICIAL_DIR/history"

# 4. systemd unit
cp "$REPO_SRC/deploy/mem0-server.service" /etc/systemd/system/mem0-server.service
sed -i "s|/opt/mem0|$ROOT_DIR|g; s|^User=.*|User=$SERVICE_USER|" /etc/systemd/system/mem0-server.service
systemctl daemon-reload

# 5. Optional start
if [ "$START" = "1" ]; then
  if grep -q "replace-with" "$OFFICIAL_DIR/.env" || grep -q "replace-with" "$ROOT_DIR/gateway.env"; then
    die "replace the placeholder secrets in $OFFICIAL_DIR/.env and $ROOT_DIR/gateway.env before START=1"
  fi
  log "building and starting Docker stack (API server, Postgres, dashboard, llm_proxy)"
  (cd "$OFFICIAL_DIR" && docker compose up -d --build)
  systemctl enable --now mem0-server.service
  log "gateway: http://<server>:8000/health"
else
  log "files prepared. Next: edit $OFFICIAL_DIR/.env and $ROOT_DIR/gateway.env, then:"
  log "  cd $OFFICIAL_DIR && docker compose up -d --build"
  log "  systemctl enable --now mem0-server.service"
fi
