# Mem0 Self-Hosted + Desktop Monitor

Self-hosted [Mem0](https://github.com/mem0ai/mem0) stack with an OpenAI-compatible compatibility gateway, a native Windows desktop monitor, and release automation that produces `Mem0Setup.msi` + a portable zip.

The repository is built around upstream Mem0 OSS **v2.2.1** (`mem0ai/mem0`, pinned commit `94c3fe9`) with two focused additions on top:

- **FastAPI compatibility gateway** (`gateway/server.py`) in front of the official API server. It keeps the official dashboard/API containers and adds request logging, paginated memory/request views, configurable LLM/embedding fallback, and caching for `GET /configure`.
- **Mem0 Monitor** (`desktop/`) — a lightweight native Rust/egui dashboard for a Mem0 VPS. No browser or Electron runtime required.

## Repository layout

```text
.
├── deploy/                  Docker Compose stack, Dockerfile, systemd unit, env template
├── desktop/                 Native Rust/egui monitor (Windows x64 primary target)
│   └── src/                 api, config, model, theme, views, widgets, app
├── gateway/                 Compatibility gateway (server.py), LLM proxy, env template
├── packaging/
│   ├── assets/              App icon generator + generated .ico/.png
│   └── wix/                 WiX v5 installer definition + license
├── patches/                 Self-hosted Mem0 patch on top of upstream 94c3fe9
├── scripts/
│   ├── setup-vps.sh         Prepare a fresh Debian/Ubuntu VPS
│   └── build-msi.ps1        Build the Windows binary + MSI locally
└── .github/workflows/       Build Windows MSI (tag or manual dispatch)
```

## Requirements

- Linux VPS (Debian 12 / Ubuntu 22.04+ recommended), Docker Engine + Compose plugin, Python 3.10+
- An OpenAI-compatible LLM/embedding provider (the example uses Gemini via `llm_proxy.py` and `GOOGLE_API_KEY`; any OpenAI-compatible endpoint also works)
- Windows 10/11 x64 for the MSI and desktop monitor
- Build from source: Rust stable, Visual Studio C++ build tools on Windows

---

## 1. Deploy the VPS stack

### Automated preparation

```bash
git clone https://github.com/Raflyf/mem0.git
cd mem0
sudo bash scripts/setup-vps.sh
```

This clones upstream Mem0 at `94c3fe9` into `/opt/mem0/official/repo`, applies `patches/mem0-selfhosted-custom.patch`, copies the Compose stack and gateway files, creates the Python venv + systemd unit, and writes two env files:

- `/opt/mem0/official/.env` — official Mem0 API/dashboard/Postgres/LLM settings
- `/opt/mem0/gateway.env` — compatibility gateway settings

Fill in the placeholders in both files (`chmod 600` is already set), then start:

```bash
sudo START=1 bash scripts/setup-vps.sh
```

Or start manually:

```bash
cd /opt/mem0/official && sudo docker compose up -d --build
sudo systemctl enable --now mem0-server.service
```

The script fails fast if placeholder `replace-with` values remain when `START=1`.

### What runs

| Service | Port | Notes |
|---|---|---|
| `mem0-official-mem0-1` (official API) | `127.0.0.1:8888` | Internal only; gateway talks to it |
| `mem0-official-dashboard-1` | `0.0.0.0:3000` | Official dashboard UI/API |
| `mem0-official-postgres-1` | `127.0.0.1:8432` | pgvector Postgres |
| `llm_proxy` | internal `8010` | OpenAI-compatible LLM/embedding fallback proxy |
| `mem0-server.service` (gateway) | `0.0.0.0:8000` | Public API surface behind your reverse proxy |

### Environment files

**`/opt/mem0/official/.env`** (see `deploy/official.env.example`):

- `POSTGRES_*` credentials and database name
- `ADMIN_API_KEY`, `JWT_SECRET`, `AUTH_DISABLED=false`
- `PUBLIC_API_URL`, `PUBLIC_DASHBOARD_URL`, `DASHBOARD_URL`
- `OPENAI_BASE_URL=http://llm_proxy:8010/v1`
- `MEM0_DEFAULT_LLM_MODEL`, `MEM0_DEFAULT_EMBEDDER_MODEL`
- `GOOGLE_API_KEY` (or comma-separated keys) for the bundled proxy
- `HISTORY_DB_PATH=/app/history/history.db`, `REQUEST_LOG_RETENTION_DAYS=30`

To use any other OpenAI-compatible provider directly, remove/ignore the `llm_proxy` service and set `OPENAI_BASE_URL` + `OPENAI_API_KEY` in `official/.env`.

**`/opt/mem0/gateway.env`** (see `gateway/.env.example`):

```dotenv
MEM0_SERVER_API_KEY=<long random key clients use as Bearer token>
MEM0_UPSTREAM_URL=http://127.0.0.1:8888
MEM0_UPSTREAM_API_KEY=<ADMIN_API_KEY from official/.env>
MEM0_HISTORY_DB_PATH=/opt/mem0/official/history/history.db
MEM0_UPSTREAM_TIMEOUT=110
# Cache TTL for upstream GET /configure calls, seconds (default 900)
MEM0_CONFIG_CACHE_TTL=900
```

Generate secrets with `openssl rand -hex 32` and keep both files out of git.

### Gateway API surface

All `/v1/*` routes require `Authorization: Bearer <MEM0_SERVER_API_KEY>`; `/health` is unauthenticated.

| Endpoint | Purpose |
|---|---|
| `GET /health` | Gateway + upstream health/version |
| `GET /v1/stats/` | Memory totals and facets (users, agents, apps, runs) |
| `GET /v1/memories/` | Paginated records (`page`, `page_size`) |
| `POST /v1/memories/`, `PUT/DELETE /v1/memories/{id}/` | CRUD pass-through to official Mem0 API |
| `POST /v3/memories/search/`, `/v2/memories/search/`, `/v1/memories/search/` | Search (also `/search`) |
| `GET /v1/entities/` | Paginated entities |
| `GET /v1/requests/` | Paginated request log from the official admin API |
| `POST /v3/memories/add/` | Add memory |
| `GET /v1/memories/{id}/history/` | Memory history |

The gateway caches successful upstream `GET /configure` responses for `MEM0_CONFIG_CACHE_TTL` seconds (default 900) and invalidates the cache on successful `POST /configure`, avoiding repeated upstream calls on every request.

### TLS / reverse proxy

Expose the gateway (`:8000`) and dashboard (`:3000`) through an HTTPS reverse proxy (Caddy, Nginx, Traefik, or your tunnel provider). Restrict port `3000` to trusted networks or protect it with the dashboard's own login; never publish `8888` or `5432`.

---

## 2. Mem0 Monitor (Windows desktop)

### Install from a release

1. Download `Mem0Setup.msi` (or `Mem0Monitor-portable-<version>-win64.zip`) from [Releases](https://github.com/Raflyf/mem0/releases/latest).
2. Run `Mem0Setup.msi` — it installs per-user to `%LOCALAPPDATA%\Programs\Mem0 Monitor` and adds a Start Menu shortcut.
3. Launch **Mem0 Monitor** and open **Settings** (`5`) to enter:
   - Gateway URL (e.g. `https://gateway.example.com`)
   - Gateway API key (`MEM0_SERVER_API_KEY`)
   - Optional InstaBox API key + machine ID for VPS telemetry
4. Press **SAVE & RECONNECT**. Config is stored at `%APPDATA%\Mem0Monitor\config.json`.

The portable zip contains a single `mem0-monitor.exe`; no installer required.

### Configuration file

```json
{
  "gateway_url": "https://gateway.example.com",
  "api_key": "mem0-gateway-key",
  "instabox_api_key": "optional",
  "instabox_machine_id": "m_xxxxxxxxxxxx",
  "instabox_api_base": "https://api.instabox.sh",
  "refresh_secs": 30,
  "auto_refresh": true
}
```

When no config file exists yet, `MEM0_MONITOR_URL` and `MEM0_MONITOR_API_KEY` seed the gateway fields.

### What the monitor shows

- **Overview `1`** — live connection/latency, 14-day write activity chart with per-day hover counts, latest captures, gateway signal panel, InstaBox VPS telemetry, and ingest mix by agent.
- **Memories `2`** — searchable ledger with user/agent/app filters and sort modes; click any record to open the inspector with full metadata JSON and copy buttons.
- **Requests `3`** — request trace with method/status filters, log-scale latency bars, and click-through inspector showing timestamp, auth type, percent-rank latency, and path/id copy actions.
- **Entities `4`** — facet distribution + sortable entity index; click an entity to see memory share and linked records.
- **Settings `5`** — edit gateway, API keys, VPS telemetry, and auto-refresh interval; shows config path.

Shortcuts: `1`–`5` switch views, `/` searches memories, `R` refreshes now, `Esc` closes the inspector. The header refresh ring and auto-refresh switch are also clickable. The window fits a 1366×768 or larger display at 100–125% scaling.

### CLI health check

```powershell
.\mem0-monitor.exe --selftest
.\mem0-monitor.exe --version
```

`--selftest` prints a JSON snapshot (connection, gateway version, memory count, request/entity counts, VPS state, latency, errors) and exits `0` when healthy, `2` otherwise. Useful for scripting and post-deploy verification.

### Build from source

```powershell
# Windows x64, Rust stable with MSVC toolchain
cargo test --release --manifest-path desktop/Cargo.toml
cargo build --release --locked --manifest-path desktop/Cargo.toml
# binary: desktop/target/release/mem0-monitor.exe (or %CARGO_TARGET_DIR%\release\mem0-monitor.exe)
```

Optional environment variables during build: `CARGO_TARGET_DIR` redirects the target directory.

### Build the MSI locally

Requires the WiX v5 CLI:

```powershell
dotnet tool install --global wix --version 5.0.2
pwsh scripts/build-msi.ps1
```

Outputs `dist/Mem0Setup.msi` and `dist/Mem0Monitor-portable-<version>-win64.zip`.

### Releases via GitHub Actions

`.github/workflows/release.yml` runs on `windows-latest`:

- Tag push `v*` → builds binary, MSI, portable zip, and publishes a GitHub Release
- Manual `workflow_dispatch` (optional `release=true`) → builds artifacts; uploads them as workflow artifacts and publishes a Release when requested

---

## 3. Patch notes

`patches/mem0-selfhosted-custom.patch` modifies the upstream Mem0 repo at commit `94c3fe9`:

- Dashboard pages (memories, entities, requests, analytics, export, etc.) show created/updated timestamps with local `HH:mm` time (e.g. `Dec 19, 2026 16:53`) and date tooltips
- Official API/dashboard adjustments for self-hosted operation (auth/login, models, request log, entity pages, analytics)
- Companion runtime pieces live in this repo: `deploy/Dockerfile`, `deploy/docker-compose.yml`, `gateway/server.py`, `gateway/llm_proxy.py`

To rebuild the stack on a VPS after changing gateway code only:

```bash
sudo systemctl restart mem0-server
```

After changing dashboard files in `/opt/mem0/official/repo`:

```bash
cd /opt/mem0/official
sudo docker compose build dashboard
sudo docker compose up -d --no-deps dashboard
```

---

## Security

- Never commit `.env`, `gateway.env`, admin credentials, or API keys. `.gitignore` excludes env files and `dist/` artifacts.
- Use long random values for `MEM0_SERVER_API_KEY`, `ADMIN_API_KEY`, `JWT_SECRET`, and `POSTGRES_PASSWORD`.
- Keep upstream API (`127.0.0.1:8888`) and Postgres (`127.0.0.1:8432`) private.
- Terminate TLS at a reverse proxy; do not send Bearer tokens over plain HTTP outside localhost.
- Rotate any credential that was ever pasted into logs or chat.

## Troubleshooting

| Symptom | Check |
|---|---|
| Monitor says **OFFLINE** | Gateway URL reachable from the machine, `https://`/`http://` prefix, `/health` returns 200 |
| Monitor says **AUTH ERROR** | `MEM0_SERVER_API_KEY` matches `gateway.env`; no trailing spaces when pasting |
| Dashboard loads but data empty | Official containers healthy (`docker compose ps`), `ADMIN_API_KEY` in `official/.env` matches `MEM0_UPSTREAM_API_KEY` in `gateway.env` |
| LLM calls fail / 429 | Check `GOOGLE_API_KEY` in `official/.env`, model availability (`MEM0_DEFAULT_LLM_MODEL`), gateway proxy logs |
| VPS telemetry unavailable | InstaBox API key + machine ID in Settings; key must belong to the same organisation as the machine |
| MSI build fails with missing `wix` | Install WiX v5 (`dotnet tool install --global wix --version 5.0.2`) and ensure `~/.dotnet/tools` is on `PATH` |

## License

MIT — see [LICENSE](LICENSE). Upstream Mem0 is licensed under Apache-2.0; the patch applies on top of the upstream checkout and retains its license.
