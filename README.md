<p align="center">
  <img src="packaging/assets/mem0.png" alt="Mem0 Monitor" width="92" height="92">
</p>

<h1 align="center">Mem0 Monitor - Self-Hosted Memory Stack for Windows</h1>

<p align="center">
  <strong>Self-hosted <a href="https://github.com/mem0ai/mem0">Mem0</a> deployment with a FastAPI compatibility gateway and a native Rust/egui Windows monitor for memories, requests, entities and VPS telemetry.</strong>
</p>

<p align="center">
  <a href="https://github.com/Raflyf/mem0/releases/latest"><img src="https://img.shields.io/github/v/release/Raflyf/mem0?style=flat&label=release&color=84CC16" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Windows-x64%20%7C%20MSI%20%2B%20portable-0078D4?style=flat" alt="Windows x64">
  <img src="https://img.shields.io/badge/Rust-eframe%200.38-000000?style=flat&logo=rust" alt="Rust and eframe">
  <img src="https://img.shields.io/badge/Mem0-upstream%20v2.2.1-111315?style=flat" alt="Upstream Mem0 v2.2.1">
  <img src="https://img.shields.io/badge/Installer-WiX%205.0.2-4B5563?style=flat" alt="WiX 5.0.2">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-454C56?style=flat" alt="MIT License"></a>
</p>

<p align="center">
  <a href="#overview">Overview</a> ·
  <a href="#highlights">Highlights</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#1-deploy-the-vps-stack">VPS Stack</a> ·
  <a href="#gateway-api-surface">Gateway API</a> ·
  <a href="#2-mem0-monitor-windows-desktop">Desktop Monitor</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="#security">Security</a> ·
  <a href="#troubleshooting">Troubleshooting</a> ·
  <a href="#credits--license">Credits</a>
</p>

---

> **Derived from upstream Mem0.** This repository is cloned and extended from [`mem0ai/mem0`](https://github.com/mem0ai/mem0), pinned to **Mem0 OSS v2.2.1** (commit `94c3fe9`). All credit for the core memory engine, API server and dashboard belongs to the Mem0 maintainers. This project adds the VPS deployment, compatibility gateway, native Windows monitor, branded MSI installer and release automation on top. See [Credits & License](#credits--license).

## Overview

**Mem0 Monitor** turns the upstream Mem0 self-hosted stack into a complete Windows-friendly product. It keeps the official Mem0 API and dashboard containers, puts a light FastAPI compatibility gateway in front, and ships a native desktop console that talks to your own gateway over HTTPS with a Bearer key.

There is no Electron, browser runtime or cloud dependency on the desktop side: `mem0-monitor.exe` is a single Rust binary built with `eframe`/`egui`.

| Area | What you get |
|---|---|
| **Desktop monitor** | Native Rust/egui console: Overview, Memories, Requests, Graph/Entities, Intel and Settings views with inspector drawers, filters, kind facets, interactive force-directed graph, dreaming console, org context editor, copy actions, six live themes and in-app update popup |
| **Windows polish** | Branded multi-resolution icon and version metadata embedded in the EXE (Task Manager, Explorer, Start Menu), clipboard paste in every field, inline validation and typed toast notifications |
| **Installer** | Branded WiX v5 `Mem0Setup.msi` with custom carbon/lime welcome, progress, finish, maintenance and remove-confirmation dialogs; portable ZIP also published |
| **Gateway** | FastAPI compatibility layer in front of the official Mem0 API: Bearer auth, `/health`, stats, paginated memories/entities/requests, search enrichment, read-model without the 1000-row cap, profile/context, documents, relations/review queue, semantic forget, scoped keys and audit |
| **Self-hosted stack** | Docker Compose deployment for Debian/Ubuntu VPS: official Mem0 API + dashboard, pgvector Postgres, multi-key LLM/embedding fallback proxy and systemd gateway unit |
| **Release pipeline** | GitHub Actions builds the release binary, MSI and portable ZIP on Windows and publishes them to GitHub Releases |

## Highlights

### Mem0 Monitor (desktop)

- **Six focused views**
  - **Overview `1`** - live connection/latency, 14-day write activity chart with per-day hover counts, latest captures, gateway signal panel, InstaBox VPS telemetry and ingest mix by agent.
  - **Memories `2`** - searchable ledger with user/agent/app/kind filters, sort modes, **+ ADD**, live **SEMANTIC** search, two-step **FORGET...** confirmation, and an inspector drawer with **EDIT**, two-click **DELETE**, metadata JSON, live **HISTORY**, **RELATIONS** and copy actions.
  - **Requests `3`** - request trace with method/status filters, log-scale latency bars, and a click-through inspector with timestamp, auth type, latency rank and path/id copy actions.
  - **Graph `4`** - interactive force-directed memory graph (`GRAPH` / `ENTITIES` mode switch) with implicit/explicit/declined/superseded controls, pan/zoom/node dragging, kind/app/text filters, neighbor focus dimming and inline node inspector; switch to **ENTITIES** for the sortable facet index and linked records.
  - **Intel `5`** - gateway intelligence panel: static/dynamic profile, org memory policy editor and scope context, dreaming worker console (dry-run & manual run), **Core Memory blocks** (`rules`/`architecture`/`preferences`/`state`), deterministic **Reflect** pattern distillation (0 LLM calls, promote-to-core button), pending review queue with approve/decline, relation suggestions and indexed documents.
  - **Settings `6`** - validated settings form for gateway URL, API key, optional InstaBox VPS telemetry and refresh behaviour, plus the live Appearance theme picker, Updates card with **CHECK FOR UPDATES**, **Access Keys** (`m0k_...` scoped key creation/revocation) and **Audit Log**.
- **First-run flow** - with no saved gateway URL, the app opens on Settings and focuses the Gateway URL field. Saving validates URL scheme and required fields inline before reconnecting.
- **Clipboard and keyboard** - `Ctrl+V` pastes into any text field (via the native `arboard` clipboard backend), `Enter` saves from a field, `1`-`6` switch views, `Ctrl+F` or `/` focuses memory search, `R` or `F5` refreshes and `Esc` closes the top inspector.
- **Clean feedback** - typed toast notifications (success / info / warning / error) with slide-and-fade motion and optional actions such as **OPEN SETTINGS** or **RETRY**; copy buttons confirm with a toast; gateway errors map to actionable banners instead of silent failures.
- **Six live themes** - Graphite Sage (calm carbon/sage default), AMOLED Noir (true black), Acrylic Glass (real Windows acrylic blur with custom tint presets and hex input), Sakura Blossom (dark plum with drifting petals), Midnight Sapphire (deep navy with twinkling stars and occasional shooting stars) and Cafe Ember (warm espresso with rising embers). Switching themes eases colours over 0.4 s; ambient motion can be turned off and pauses when the window is hidden.
- **Native in-app updates** - a silent GitHub Releases check runs on launch; when a newer version exists, a native modal opens with release notes, streams the MSI or portable ZIP directly inside the app with a progress bar, verifies the asset SHA-256 digest when published, restricts downloads to HTTPS GitHub hosts, and launches the MSI installer natively (`msiexec /i`) or reveals the ZIP in Explorer (with browser fallback only on error). **LATER** snoozes until next launch; **SKIP** remembers the version. `--check-update` exposes the same check as JSON.
- **Smooth, light UI** - eased hover/active transitions on navigation, buttons, switches, chips and theme tiles; a single snapshot worker overlaps gateway and VPS requests and pauses polling while the window is hidden; repaints scale down to a calm 320 ms when nothing is animating. The three-eye Mem0 mark, multi-resolution `.ico` and Windows version resource come from `desktop/build.rs`.

### Branded installer and releases

- Custom WiX v5 UI using generated brand bitmaps in `packaging/wix/assets/`: dark brand panel, license step (MIT), progress, finish, maintenance (Repair / Uninstall) and a separate remove confirmation dialog.
- Per-user install to `%LOCALAPPDATA%\Programs\Mem0 Monitor`, Start Menu shortcut, Add/Remove Programs metadata, MajorUpgrade support; uninstall removes the app and shortcut while keeping user settings in `%APPDATA%\Mem0Monitor`.
- Release workflow at `.github/workflows/release.yml` publishes `Mem0Setup.msi` and `Mem0Monitor-portable-<version>-win64.zip`.

## Architecture

```text
Windows 10/11 x64
+-------------------------------+
|  Mem0 Monitor (Rust / egui)   | ----- HTTPS + Bearer token -----+
+-------------------------------+                                 |
                                                                  v
Linux VPS
  reverse proxy (TLS) --> Mem0 Gateway (FastAPI, :8000)
                               |-- official Mem0 API (Docker, 127.0.0.1:8888)
                               |-- dashboard UI (Docker, :3000)
                               |-- Postgres + pgvector (Docker, 127.0.0.1:8432)
                               |-- request history DB (SQLite, shared volume)
                               '-- llm_proxy (:8010, internal) --> LLM / embedding providers
```

### Repository layout

```text
.
├── CHANGELOG.md                Side-by-side desktop/gateway version matrix and release checklist
├── deploy/                     Docker Compose stack, Dockerfile, systemd unit, env template
├── desktop/                    Native Rust/egui monitor (Windows x64 primary target)
│   ├── build.rs                Embeds the branded .ico + VERSIONINFO into the EXE
│   ├── Cargo.toml              mem0-monitor 0.2.0 (eframe 0.38, clipboard + links features)
│   └── src/                    api, ambient, config, graph, model, theme, update, widgets, app, views/
├── gateway/                    Compatibility gateway (server.py), mem0_ext/ (ext v1.3.1), tests/, LLM proxy, env template
│   └── tests/                  Unit tests, cross-harness contract tests, and live bench_accuracy.py
├── packaging/
│   ├── assets/                 Icon generator + generated mem0.ico / mem0.png
│   └── wix/                    WiX v5 installer source, license, branded BMP assets
├── patches/                    Self-hosted Mem0 patch on top of upstream 94c3fe9
├── scripts/
│   ├── setup-vps.sh            Prepare a fresh Debian/Ubuntu VPS
│   └── build-msi.ps1           Build the release binary + MSI + portable ZIP locally
└── .github/workflows/          Tag/dispatch workflow: build Windows MSI and release
```

## Requirements

- **VPS** - Linux (Debian 12 / Ubuntu 22.04+ recommended), Docker Engine with Compose plugin, Python 3.10+
- **Model provider** - any OpenAI-compatible LLM/embedding endpoint; the bundled example uses Gemini through `gateway/llm_proxy.py` with `GOOGLE_API_KEY`
- **Desktop** - Windows 10/11 x64 for the MSI, portable ZIP and monitor
- **Build from source** - Rust stable, Visual Studio C++ build tools on Windows; WiX v5 CLI for the MSI

---

## 1. Deploy the VPS stack

### Automated preparation

```bash
git clone https://github.com/Raflyf/mem0.git
cd mem0
sudo bash scripts/setup-vps.sh
```

The script clones upstream Mem0 at `94c3fe9` into `/opt/mem0/official/repo`, applies `patches/mem0-selfhosted-custom.patch`, copies the Compose stack and gateway files, creates the Python venv + systemd unit and writes two environment files:

- `/opt/mem0/official/.env` - official Mem0 API, dashboard, Postgres and LLM settings
- `/opt/mem0/gateway.env` - compatibility gateway settings

Fill in the placeholders in both files (`chmod 600` is already applied), then start:

```bash
sudo START=1 bash scripts/setup-vps.sh
```

The script fails fast if placeholder `replace-with` values remain when `START=1`.

Or start manually:

```bash
cd /opt/mem0/official && sudo docker compose up -d --build
sudo systemctl enable --now mem0-server.service
```

### What runs

| Service | Port | Notes |
|---|---|---|
| `mem0-official-mem0-1` (official API) | `127.0.0.1:8888` | Internal only; the gateway talks to it |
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

To use another OpenAI-compatible provider directly, remove or ignore the `llm_proxy` service and set `OPENAI_BASE_URL` + `OPENAI_API_KEY` in `official/.env`.

**`/opt/mem0/gateway.env`** (see `gateway/.env.example`):

```dotenv
MEM0_SERVER_API_KEY=<long random key clients use as Bearer token>
MEM0_UPSTREAM_URL=http://127.0.0.1:8888
MEM0_UPSTREAM_API_KEY=<ADMIN_API_KEY from official/.env>
MEM0_HISTORY_DB_PATH=/opt/mem0/official/history/history.db
MEM0_UPSTREAM_TIMEOUT=110
# Cache TTL for upstream GET /configure calls, seconds (default 900)
MEM0_CONFIG_CACHE_TTL=900

# Optional intelligence layer (see gateway/.env.example for every toggle)
MEM0_DB_DSN=postgresql://mem0_gateway:<password>@127.0.0.1:8432/postgres
MEM0_EMBED_URL=http://127.0.0.1:8011
MEM0_EMBED_DIMS=768
MEM0_READ_CACHE_TTL=20
MEM0_DREAMING_ENABLED=false
# ext v1.2.0 accuracy & scope guards (defaults shown)
MEM0_HYBRID_MEMORY_SEARCH=true
MEM0_EXPAND_WORKSPACE_APP=false
MEM0_NORMALIZE_MEMORY_KIND=true
MEM0_VERSION_FRESHNESS=true
```

`MEM0_DB_DSN` is optional: without it the gateway still boots and falls back to the
upstream list endpoint (capped at 1000 rows) plus a local SQLite extension store.
With it, `GET /v1/memories/` reads `public.memories` directly and the gateway keeps
its extension tables in the `mem0_ext` schema. A dedicated login role only needs
`SELECT` on `public.memories` and ownership of `mem0_ext`.

Generate secrets with `openssl rand -hex 32` and keep both files out of git.

**Repository root `.env`** (see `.env.example`) - local operator/client configuration (gitignored, never commit):

- `MEM0_VPS_URL`, `MEM0_SERVER_API_KEY` - public gateway URL and client API token
- `MEM0_DASHBOARD_PRIVATE_URL` - private official dashboard admin URL
- `MEM0_INSTABOX_API_KEY`, `MEM0_INSTABOX_MACHINE_ID`, `MEM0_INSTABOX_MACHINE_NAME`, `INSTABOX_API_BASE` - InstaBox VPS telemetry/exec settings for the Mem0 machine
- `MEM0_BACKUP_PASSPHRASE` - backup encryption passphrase for Ops backup/restore scripts

### Gateway API surface

All `/v1/*`, `/v2/*` and `/v3/*` routes require `Authorization: Bearer <key>`, `Authorization: Token <key>`, or `X-API-Key: <key>`; `/health` is unauthenticated. `/search` accepts either a gateway API token or an official dashboard JWT (invalid `m0k_` tokens fail closed with `401`).

| Endpoint | Purpose |
|---|---|
| `GET /health` | Gateway + upstream health/version |
| `GET /v1/ping/`, `GET /v1/stats/` | Auth probe, memory totals and facets (users, agents, apps, runs) |
| `GET /v1/memories/` | Paginated records (`page`, `page_size`) |
| `GET /v1/memories/{id}/`, `POST /v1/memories/`, `PUT/DELETE /v1/memories/{id}/` | CRUD pass-through to the official Mem0 API |
| `POST /v3/memories/add/`, `POST /v3/memories/`, `POST /v2/memories/` | Add memories |
| `POST /v3/memories/search/`, `/v2/memories/search/`, `/v1/memories/search/`, `/search` | Search |
| `GET /v1/memories/{id}/history/`, `GET /v1/history/`, `GET /v1/event/{event_id}/` | Memory history, recent history, event lookup |
| `GET /v1/requests/` | Paginated request log from the official admin API |
| `GET /v1/entities/`, `GET /v2/entities/`, `DELETE /v1/entities/{entity_type}/{entity_id}/`, `DELETE /v2/entities/{entity_type}/{entity_id}/` | Entity views and deletes |
| `DELETE /v1/memories/` | Bulk delete |
| `GET /v1/context/`, `PUT /v1/context/org/`, `PUT/DELETE /v1/context/scope/` | Organisation/scope context injected into `add` prompts |
| `GET/POST /v1/profile/` | Deterministic static/dynamic profile with buckets (no LLM call), cached per scope |
| `POST/GET /v1/documents/`, `GET/DELETE /v1/documents/{doc_id}/`, `POST /v1/documents/search/` | RAG-lite document chunking with the local embedder and pgvector/lexical hybrid search |
| `GET /v1/relations/`, `GET /v1/memories/{id}/relations/`, `POST /v1/relations/{id}/review/` | Relation suggestions (`updates`, `duplicate`, `extends`, `derives`, `linked`) and review decisions |
| `GET /v1/review/`, `POST /v1/review/{id}/` | Review queue for relation and duplicate suggestions |
| `POST /v1/forget/preview/` (dry run), `POST /v1/forget/execute/` | Two-step semantic forget: preview returns candidate ids in a token; execution atomically claims the token, requires `confirm: true` and deletes only previewed ids |
| `GET /v1/memories/{id}/validity/` | Bi-temporal validity record (`valid_from`, `valid_until`, `superseded_by`, `is_current`) for a memory |
| `GET /v1/core/`, `GET/PUT/DELETE /v1/core/{block}/` | Bounded self-editable Core Memory blocks (`user_id`, optional `app_id`; `DELETE` requires `delete` scope) |
| `GET/POST /v1/reflect/` | Deterministic observation clustering across recurring learnings/errors (0 LLM calls) |
| `GET /v1/graph/`, `GET /v1/audit/`, `GET/POST/DELETE /v1/access/keys/`, `GET /v1/dreaming/status/`, `POST /v1/dreaming/run/` | Relation graph (`limit=0` loads ALL memories up to `MEM0_GRAPH_MAX_NODES_ALL`), master-only audit log, hashed scoped API keys and opt-in consolidation worker |

Search responses (`ext v1.2.0`) are enriched without extra LLM calls:
- **Hybrid BM25 + exact-token RRF** (`hybrid_lexical`, default `true`): fuses pgvector hits with exact technical symbol/path/error-code matches while enforcing word-boundary matching for short plain tokens (`<=4` chars).
- **Bi-temporal point-in-time queries** (`as_of=<ISO-8601 date/timestamp>`): filters memories valid at that instant using `mem0_ext.memory_validity` (confirmed `updates`/`duplicate` relations close `valid_until` and set `superseded_by`; undo reopens them). Pass `include.temporal: true` or `explain: true` to attach `temporal` metadata.
- **Strict workspace scope** (`MEM0_EXPAND_WORKSPACE_APP=false` default): explicit `app_id="rafly-workspace"` queries stay strictly isolated instead of leaking other projects (`ip-test`, `opensource`, etc.). Omit `app_id` when a global cross-project search is intentional.
- **Kind normalization** (`MEM0_NORMALIZE_MEMORY_KIND=true` default): conservatively reclassifies non-error memories stamped `error_resolution` into `verification`, `implementation`, `decision`, or `project_learning` without mutating `public.memories` (original label retained in `metadata.raw_kind`).
- **Version freshness** (`MEM0_VERSION_FRESHNESS=true` default): demotes superseded release memories on the same `(subject, major)` track unless the query pins a specific version, passes `as_of`, or asks for history/changelog.
- **Post-processing & failover**: superseded/declined memories are filtered, near-duplicates are dropped (shingle Jaccard), kinds are diversified, fresh dynamic kinds get a recency boost across both `score` and `_rrf_score`, and `max_chars`, `max_total_chars`, `compact`, `dedupe`, `diversity`, `recency_boost` and `include.related` are honoured. `search_mode` accepts `memories`, `chunks` or `hybrid` (RRF merge). If upstream search fails the gateway answers `503` with `Retry-After: 5` instead of a misleadingly empty result. `llm_proxy.py` caps chat attempts at `18s` / `45s` total deadline with a `90s` cooldown on `503` high-demand models.

Scoped keys (`m0k_...`) are stored as SHA-256 hashes with least-privilege scopes (`read`, `write`, `delete`, `admin`) and optional `user_id`/`app_id` restrictions; the master `MEM0_SERVER_API_KEY` keeps full access. Every mutating call and every scoped-key operation is recorded in `audit_log`.

The gateway caches successful upstream `GET /configure` responses for `MEM0_CONFIG_CACHE_TTL` seconds (default 900) and invalidates the cache on successful `POST /configure`, avoiding repeated upstream calls on every request.

### TLS / reverse proxy

Expose the gateway (`:8000`) and dashboard (`:3000`) through an HTTPS reverse proxy (Caddy, Nginx, Traefik or your tunnel provider). Restrict port `3000` to trusted networks or protect it with the dashboard's own login; never publish `8888` or `5432`.

---

## 2. Mem0 Monitor (Windows desktop)

### Install from a release

1. Download `Mem0Setup.msi` (or `Mem0Monitor-portable-<version>-win64.zip`) from [Releases](https://github.com/Raflyf/mem0/releases/latest).
2. Run `Mem0Setup.msi`. It installs per-user to `%LOCALAPPDATA%\Programs\Mem0 Monitor` and adds a Start Menu shortcut.
3. Launch **Mem0 Monitor**. On first run the app opens on **Settings** with the Gateway URL field focused.
4. Enter the Gateway URL (e.g. `https://gateway.example.com`) and the Gateway API key (`MEM0_SERVER_API_KEY`), then press **SAVE & RECONNECT** (or `Enter`).
5. Optionally add the InstaBox API key and machine ID in the same view to show VPS telemetry.

Settings are stored at `%APPDATA%\Mem0Monitor\config.json`. The portable ZIP contains only `mem0-monitor.exe`; no installer is required.

### Installer behaviour

- Installer dialogs are custom branded WiX panels; the MIT license must be accepted before installation.
- **Repair** repairs the installed files in place; **Uninstall** asks for confirmation and then removes the app and Start Menu shortcut.
- User settings in `%APPDATA%\Mem0Monitor` are intentionally kept across uninstall/reinstall.
- Installed copies of the same major version are upgraded by a newer MSI; older versions are blocked with a clear message.

### Views and shortcuts

| Key | Action |
|---|---|
| `1` - `6` | Switch between Overview, Memories, Requests, Graph, Intel and Settings |
| `Ctrl+F` / `/` | Focus memory search |
| `R` / `F5` | Refresh now |
| `Enter` | Save from a Settings field |
| `Ctrl+V` | Paste into any focused text field |
| `Esc` | Close the topmost open inspector |

The header refresh ring and the auto-refresh switch are also clickable. The auto-refresh interval accepts 5-3600 seconds. The window fits a 1366x768 or larger display at 100-125% scaling.

### Configuration file

```json
{
  "gateway_url": "https://gateway.example.com",
  "api_key": "mem0-gateway-key",
  "instabox_api_key": "optional",
  "instabox_machine_id": "m_xxxxxxxxxxxx",
  "instabox_api_base": "https://api.instabox.sh",
  "refresh_secs": 30,
  "auto_refresh": true,
  "theme": "graphite",
  "accent_hex": "#8AB4F8",
  "ambient_motion": true,
  "dismissed_update": ""
}
```

When no config file exists yet, `MEM0_MONITOR_URL` and `MEM0_MONITOR_API_KEY` seed the gateway fields.

### CLI health check

```powershell
.\mem0-monitor.exe --selftest
.\mem0-monitor.exe --check-update
.\mem0-monitor.exe --version
```

`--selftest` prints a JSON snapshot (app version, connection, gateway version, memory count, request/entity counts, VPS state, latency, errors) and exits `0` when healthy, `2` otherwise. `--check-update` prints the parsed GitHub Releases result (current/latest version, availability, release notes and asset URLs) and exits `0` on success or `2` on network/API errors. Useful for scripting and post-deploy verification.

### Build from source

```powershell
# Python gateway + cross-harness contract tests
python -m pytest gateway/tests -q
# Live golden accuracy benchmark (skips cleanly if env vars are absent)
python gateway/tests/bench_accuracy.py --require-live

# Windows x64, Rust stable with the MSVC toolchain
cargo clippy --manifest-path desktop/Cargo.toml --all-targets -- -D warnings
cargo test --release --manifest-path desktop/Cargo.toml
cargo build --release --locked --manifest-path desktop/Cargo.toml
# binary: desktop/target/release/mem0-monitor.exe (or %CARGO_TARGET_DIR%\release\mem0-monitor.exe)
```

Optional environment variables during build: `CARGO_TARGET_DIR` redirects the target directory. The icon and version resource are embedded by `desktop/build.rs` from `packaging/assets/mem0.ico`.

### Build the MSI locally

Requires the WiX v5 CLI:

```powershell
dotnet tool install --global wix --version 5.0.2
pwsh scripts/build-msi.ps1
```

Outputs `dist/Mem0Setup.msi` and `dist/Mem0Monitor-portable-<version>-win64.zip`.

Regenerating brand assets is optional; the generated files are checked in:

```powershell
python packaging/assets/make_icon.py            # packaging/assets/mem0.ico + mem0.png
python packaging/assets/make_installer_art.py   # packaging/wix/assets/*.bmp
```

Both asset scripts require Python 3 with Pillow (`pip install pillow`).

### Releases via GitHub Actions

`.github/workflows/release.yml` runs on `windows-latest`:

- **Tag push `v*`** - reads the version from the tag, builds the release binary, MSI and portable ZIP, and publishes a GitHub Release.
- **Manual `workflow_dispatch`** - builds the same artifacts, uploads them as workflow artifacts, and publishes a Release when `release=true` is selected.

---

## Security

- Never commit `.env`, `gateway.env`, admin credentials or API keys. `.gitignore` excludes env files and `dist/` artifacts.
- Use long random values for `MEM0_SERVER_API_KEY`, `ADMIN_API_KEY`, `JWT_SECRET` and `POSTGRES_PASSWORD`.
- Keep the upstream API (`127.0.0.1:8888`) and Postgres (`127.0.0.1:8432`) private.
- Terminate TLS at a reverse proxy; do not send Bearer tokens over plain HTTP outside localhost.
- Rotate any credential that was ever pasted into logs or chat.
- Scope keys for agents: issue `m0k_...` keys with only `read`/`write` and `user_id`/`app_id` restrictions; only the master key can read `/v1/audit/` or manage keys.
- The gateway's Postgres role only needs `SELECT` on `public.memories` plus ownership of `mem0_ext`; never reuse the upstream superuser in `MEM0_DB_DSN`.
- The optional dreaming worker never deletes or merges memories: it only creates review suggestions and is disabled by default.

## Troubleshooting

| Symptom | Check |
|---|---|
| Monitor says **OFFLINE** | Gateway URL reachable from the machine, `https://`/`http://` prefix present, `/health` returns `200` |
| Monitor says **AUTH ERROR** | `MEM0_SERVER_API_KEY` matches `gateway.env`; no trailing spaces when pasting |
| Settings error **Gateway URL required** | Enter the full gateway URL, including the `https://` scheme |
| Dashboard loads but data is empty | Official containers healthy (`docker compose ps`); `ADMIN_API_KEY` in `official/.env` matches `MEM0_UPSTREAM_API_KEY` in `gateway.env` |
| LLM calls fail / 429 | Check `GOOGLE_API_KEY` in `official/.env`, model availability (`MEM0_DEFAULT_LLM_MODEL`) and gateway proxy logs |
| VPS telemetry unavailable | InstaBox API key + machine ID in Settings; the key must belong to the same organisation as the machine |
| MSI build fails with missing `wix` | Install WiX v5 (`dotnet tool install --global wix --version 5.0.2`) and ensure `~/.dotnet/tools` is on `PATH` |
| Task Manager or Explorer shows the old icon | Windows caches EXE icons; rebuild the binary (`desktop/build.rs` embeds `mem0.ico`) or restart Explorer |

## Credits & License

- **Upstream project:** [Mem0](https://github.com/mem0ai/mem0) by the Mem0 maintainers, licensed under Apache-2.0. This repository is derived from Mem0 OSS **v2.2.1** at commit `94c3fe9`; the upstream patch in `patches/` retains its license.
- **This repository:** gateway compatibility layer, VPS deployment scripts, native desktop monitor, branded installer assets and release automation - MIT, see [LICENSE](LICENSE).
