# Changelog

All notable changes to **Mem0 Monitor (desktop)** and **Gateway Extensions (`mem0_ext`)** are documented here. Release workflow `.github/workflows/release.yml` extracts the matching `## vX.Y.Z` section automatically when publishing a GitHub Release.

## Unreleased

No unreleased changes yet.

---

## v0.2.1

### Fixed & Performance

- **Snapshot cap raised & sync accelerated (`desktop/src/api.rs`, `gateway/server.py` `ext v1.3.2`)**:
  - Raised `/v1/memories/` max `page_size` from `100` to `1000` (and `/v1/entities/` to `500`), added `GZipMiddleware(minimum_size=1024)` paired with `ureq` `gzip` feature (~6.4x smaller wire payloads: `220 KB` gzipped per 1,000 memories), and bumped desktop snapshot paging to `100 x 1000` (`100,000` memories max, `30s` page timeout, `45s` `ALL` graph timeout) so `2,550+` memories load in `3` fast requests with zero `cap reached` banner.
- **Circular, airy `ALL NODES` memory graph (`desktop/src/graph.rs`, `desktop/src/views/graph.rs`)**:
  - Switched `graph_scales()` from `1.65x` stretched ellipse to strictly isotropic `1:1` circular scaling so the galaxy stays genuinely round (`bulat`) at every aspect ratio.
  - Replaced box-extent normalization and bimodal app-lobe seeding with golden-angle hub-centered sunflower seeding, damped short-range repulsion (`1 / (d * (1 + d / cutoff))`), degree-weighted central gravity, and Euclidean radial normalization — eliminating both the hollow center and outer-rim pile-up at `2,550+` nodes.
  - Scaled dense starfield node radii down (`1.25–3.4px`), removed heavy dark outlines when zoomed out (`>850` nodes, `zoom < 1.35`), softened unfocused edges (`26` alpha), and aligned canvas min height (`220px`) to prevent bottom legend clipping.
- **VPS hybrid incremental + chunked offsite backup (deployed outside this repo in `chat-bot-rebuild/scripts/mem0-vps/`)**:
  - Weekly full base (`<= 35 MiB` chunks + atomic `.manifest.json`) + daily cumulative row-level delta (`public.memories` / `memories_entities` changes & deletes only, `~3 MiB/day` instead of `54 MiB/day`), tiered + `700 MiB` byte-budget Supabase retention, and updated `mem0-restore-drill.py` verified end-to-end against Supabase Storage.

### Verification and limits

- `python -m pytest gateway/tests -q`: 92 passed (including `page_size=500` pagination test).
- `cargo clippy --locked --manifest-path desktop/Cargo.toml --all-targets -- -D warnings`: 0 warnings, 0 errors.
- `cargo test --locked --manifest-path desktop/Cargo.toml`: 24 passed (including circular symmetry & non-rim-clustering assertions on 720-node graph).
- Release binary, WiX v5 MSI, portable ZIP, and `SHA256SUMS.txt` published via GitHub Actions.

---

## v0.2.0

### Added

- **`ALL NODES` full-vault graph mode (`limit=0`) + Gateway `ext v1.3.1`**:
  - Memory Graph scale selector now cycles `300 MAX` -> `500 MAX` -> `800 MAX` -> `ALL NODES` (`limit=0`, uncapped up to `MEM0_GRAPH_MAX_NODES_ALL=5000`), with a 30s graph fetch timeout and wider `25%–600%` zoom range.
  - Replaced `O(N^2)` Postgres cross-join bottleneck on large graphs in `gateway/mem0_ext/storage.py` with exact BLAS cosine similarity (`<=1,600` nodes, `~0.5s` for `1,160+` memories) and `O(N log N)` pgvector `HNSW LATERAL` lookup (`>1,600` nodes), plus proportional `max_edges` scaling so full-vault graphs stay richly connected without turning into a hairball.
  - Added a deterministic spatial-grid + cell-centroid force layout (`BTreeMap`) and spatial-grid anti-overlap in `desktop/src/graph.rs` for graphs above `550` nodes, plus adaptive starfield node sizing and fast dimmed-edge rendering so `1,160+` memories lay out and animate smoothly.

### Fixed & Performance

- **Airier widescreen graph spacing (`desktop/src/graph.rs`, `desktop/src/views/graph.rs`)**:
  - Normalized layout by the 96th-percentile extent (soft-compressing extreme outliers) with stronger repulsion (`2.15x`), calmer spring pull, and degree-aware anti-overlap so dense clusters no longer clump in the center.
  - Expanded canvas projection horizontally (`up to 1.65x` widescreen aspect) with finer neuron radii (`1.6–6.0px` scaled by density), softer unfocused edges (`52` alpha), and zero idle label clutter until hovering, toggling `LABELS`, or zooming past `215%`.
- **Non-blocking corner hover HUD (`draw_hover_hud`)**:
  - Moved the hover detail preview card off the hovered node into a docked top-right corner HUD (automatically flipping to top-left when the pointer is in the top-right quadrant) with a separate right-aligned `LINKS` counter so neighboring nodes and synapses stay completely unobstructed.
  - Replaced the large on-node hover box with a compact single-line tag below the node, and measured bottom-left edge legend width dynamically to prevent clipping.

### Verification and limits

- `python -m pytest gateway/tests -q`: 92 passed.
- `cargo clippy --locked --manifest-path desktop/Cargo.toml --all-targets -- -D warnings`: 0 warnings, 0 errors.
- `cargo test --locked --manifest-path desktop/Cargo.toml`: 24 passed (including 720-node large-graph spatial-grid determinism test).
- Release binary, WiX v5 MSI, portable ZIP, and `SHA256SUMS.txt` published via GitHub Actions.

---

## v0.1.9

### Added

- **Obsidian-style Second-Brain Memory Graph (`Graph 4`)**:
  - **Smooth 1-hop & 2-hop focus choreography (`1-HOP` / `2-HOP` toggle)**: hovering or selecting a neuron smoothly fades unrelated nodes to distant stars, illuminates direct synapses with curved quadratic Bezier arcs and travelling neural pulse signals (paused when `ambient_motion` is off or window is hidden), and glows 2-hop associations.
  - **Rich floating hover preview card**: shows colored kind header, `app_id`, link count, wrapped memory preview, and per-relation connection breakdown without needing to click first.
  - **Tactile elastic node dragging**: dragging a node gently pulls its direct connected neighbors along damped springs.
  - **Non-overlapping hub labels**: top high-degree hub nodes automatically display collision-checked labels even at default zoom; zooming in or toggling `LABELS` reveals more.
  - **Clickable edge-type legend filter & node-cap selector**: click `SIMILAR`, `SESSION`, `FILE`, `PROJECT`, or `EXPLICIT` in the legend bar to toggle link layers live; cycle `300 MAX` / `500 MAX` / `800 MAX` in the toolbar as your memory vault grows.
  - **Inspector hover sync**: hovering any connection card inside `NODE DETAIL` highlights that exact target neuron and synapse on the canvas.
- **Gateway `ext v1.3.0` graph topology upgrade (0 LLM calls, deployed on VPS)**:
  - Per-node top-k pgvector similarity selection (`ROW_NUMBER() OVER (PARTITION BY node_id)` with single-pass `a.id < b.id`) prevents duplicate clusters from starving newer topics, raising connected coverage from `78.7%` to `93.7%` (`deg0` orphans `64 -> 19` at 300 nodes; `94.8%` connected at 500 nodes) and increasing link density (`244 -> 489` edges at 300 nodes).
  - Deterministic file/artifact mention linking in `gateway/mem0_ext/graph.py` connects memories touching the same code module or project artifact (`file` edges `0 -> 82` at 300 nodes) without mutating `node.files`.

### Fixed & Performance

- **Eliminated detached outer ring in `desktop/src/graph.rs`**: replaced the `base_r = 420.0` orphan ring with community-aware `app_id` lobe seeding, uniform gentle gravity, weighted synapse springs, and degree-scaled anti-overlap spacing.

### Verification and limits

- `python -m pytest gateway/tests -q`: 91 passed (including per-node cap and implicit artifact linking tests).
- `cargo clippy --locked --manifest-path desktop/Cargo.toml --all-targets -- -D warnings`: 0 warnings, 0 errors.
- `cargo test --locked --manifest-path desktop/Cargo.toml`: 23 passed (including orphan integration, curved edge, and edge-bucket tests).
- Release binary, WiX v5 MSI, portable ZIP, and `SHA256SUMS.txt` published via GitHub Actions.

---

## v0.1.8

### Added

- **`capture_mode` filter & badges in Mem0 Monitor (`Memories 2`)**:
  - Added a `MODE` dropdown filter alongside `USER`, `AGENT`, `APP`, and `KIND` (included in `CLEAR FILTERS  X`) backed by `memory_capture_mode()` in `desktop/src/model.rs`.
  - Rendered color-coded `capture_mode` pills (`SELF_LEARNING` accent, `SESSION_DIGEST` gold, `EXCHANGE` cyan, `INCREMENTAL_STEP` dim) directly below the `kind` pill on every ledger row (`58px` row height with dynamic right-side reservation so metadata never overlaps), on live `SEMANTIC` search hit cards, and inside the Memory inspector drawer (wrapped cleanly with timestamp underneath).
  - Displayed `capture_mode` and `raw_kind` (when normalized by gateway `ext v1.2.0`) in the inspector key-value metadata rows, and updated table header to `KIND / MODE`.
- **Gateway `ext v1.2.0` accuracy, freshness, and isolation guards** (`fe6a917`, deployed on VPS):
  - `strict_workspace_scope` (`MEM0_EXPAND_WORKSPACE_APP=false` default): stops silent cross-project leakage from other `app_id`s into `rafly-workspace` queries (live `Noise@5` dropped from `31.11%` to `0.00%`).
  - `kind_normalization` (`MEM0_NORMALIZE_MEMORY_KIND=true` default): conservatively reclassifies non-error `error_resolution` entries into `project_learning`, `implementation`, `verification`, or `decision` without mutating `public.memories` (original label kept in `metadata.raw_kind`; live misclass rate dropped from `21.09%` to `0.00%`).
  - `version_freshness` (`MEM0_VERSION_FRESHNESS=true` default): demotes superseded release memories on the same `(subject, major)` track unless the query specifies a version, `as_of`, or history keywords.
  - Reusable live benchmark (`gateway/tests/bench_accuracy.py`), v1.2 unit tests (`gateway/tests/test_extensions_v12.py`), and cross-harness contract regression tests (`gateway/tests/test_harness_contracts.py` covering Antigravity, OpenCode, and DSH).

### Fixed & Performance

- **Hybrid RRF precision & recency**: word-boundary matching for short plain tokens (`<=4` chars) in `lexical_hybrid_fuse`, expanded EN/ID stopwords, and multiplied `_rrf_score` alongside `score` in `recency_boost` and `version_freshness`.
- **LLM proxy failover bounds (`gateway/llm_proxy.py`)**: tightened `CHAT_ATTEMPT_TIMEOUT` (`50s -> 18s`), `CHAT_TOTAL_DEADLINE` (`95s -> 45s`), timeout cooldown (`15s -> 60s`), and `503` model cooldown (`20s -> 90s`).
- **Rust Clippy hygiene & CI gate**: cleared all 66 warnings and 2 `approx_constant` errors across `desktop/src` (migrated deprecated `egui::Id::new` / `Ui::id`, removed dead helpers, added `#[allow(dead_code)]` on serde DTOs) and enforced `cargo clippy --locked --all-targets -- -D warnings` in `.github/workflows/release.yml`.

### Documentation

- Synced `README.md` with `/v1/core*`, `/v1/reflect/`, `/v1/memories/{id}/validity/`, bi-temporal `as_of` queries, and `ext v1.2.0` toggles.

### Verification and limits

- `python -m pytest gateway/tests -q`: 90 passed.
- `cargo clippy --locked --manifest-path desktop/Cargo.toml --all-targets -- -D warnings`: 0 warnings, 0 errors.
- `cargo test --locked --manifest-path desktop/Cargo.toml`: 21 passed (including `capture_mode` filter, facet, and fallback tests).
- Release binary, WiX v5 MSI, portable ZIP, and `SHA256SUMS.txt` published via GitHub Actions.

---

## v0.1.7

### Added

- **Core Memory blocks in Intel tab (`5`)**: view, create, edit, and delete bounded self-editable Core Memory blocks (`rules`, `architecture`, `preferences`, `state`) backed by `/v1/core/`.
- **Deterministic Reflect panel**: surface recurring learnings and error patterns from `/v1/reflect/` (0 LLM calls) with one-click promote-to-core support.
- **Bi-Temporal Validity in Memory inspector**: displays `valid_from`, `valid_until`, `superseded_by`, and current validity state via `/v1/memories/{id}/validity/`.
- **Gateway `ext v1.1.0` / `v1.1.1` intelligence upgrades**:
  - Hybrid BM25 + exact-token RRF fusion on `public.memories` (`lexical_hybrid_fuse`).
  - Bi-temporal validity tracking (`mem0_ext.memory_validity`) closed on confirmed `updates`/`duplicate` relations and reopened on undo.
  - `?id_prefix=` fast lookup for short memory IDs in `GET /v1/memories/` and tightened `_STOPWORDS_HYBRID`.
  - Cross-harness MCP/plugin parity: 5 MCP tools in Antigravity (`search_memories`, `save_memory`, `get_memory`, `core_memory`, `reflect`) plus OpenCode/DSH v1.1 tool parity.

### Verification and limits

- `python -m pytest gateway/tests -q`: 77 passed.
- `cargo test --locked --manifest-path desktop/Cargo.toml`: 21 passed.
- Release build and WiX v5 MSI + portable ZIP packaging passed on GitHub Actions.

---

## v0.1.6

### Added

- **Smooth UI transitions & hover micro-interactions**: eased hover/active states and calmer tab transitions across navigation, controls, chips, and theme cards.
- **Local embedding LRU + TTL cache (`gateway/llm_proxy.py`)**: caches short/query embeddings (512 entries, 600s TTL) to cut repeated search latency without extra CPU queueing.

### Fixed & Performance

- **Graph `NODE DETAIL` inspector clipping bug**: switched panel layout to `top_down` with explicit wrapping width so title, close button, and kind chip no longer clip off-screen.
- **Graph readability & layout spacing**: wider airy spacing with 22-sweep anti-overlap passes so edges and node clusters stay legible.
- **Gateway search clause pruning**: `_prune_subsumed_clauses` removes redundant search clauses to reduce upstream fan-out latency.

### Verification and limits

- Release binary, MSI, and portable ZIP built and verified via GitHub Actions.
- `MEM0_DREAMING_ENABLED=true` enabled on live VPS deployment.

---

## v0.1.5

### Added

- **Native in-app updater**: downloads MSI or portable ZIP directly inside Mem0 Monitor with a live progress bar, restricts downloads to HTTPS GitHub hosts, verifies SHA-256 asset digests when published, and launches `msiexec /i` natively (or reveals the ZIP in Explorer).
- **Access Keys & Audit Log panels (Settings `6`)**: issue and revoke hashed `m0k_...` scoped API keys (`read`/`write`/`delete`/`admin`, optional `user_id`/`app_id` bounds) and browse the master-only audit log.
- **Memory CRUD, live semantic search, and two-step Forget (Memories `2`)**: **+ ADD**, inline **EDIT**, two-click **DELETE**, **SEMANTIC** search mode, live **HISTORY** and **RELATIONS** in the inspector drawer, and preview-then-confirm **FORGET...**.

### Fixed & Performance

- **Fixed `LOCAL_EMBED_TIMEOUT` `NameError` in `gateway/llm_proxy.py`**: eliminated live `503` failures on local embedding queue submissions and added end-to-end queue tests.
- **Containerized upstream patch copy (`deploy/Dockerfile`)**: copied patched `repo/mem0/memory/main.py` into `site-packages` so `linked_memory_ids` stays active in production images, plus upstream SSRF/no-redirect/CSV hardening.

### Verification and limits

- Release build, gateway tests, and desktop unit tests passed on GitHub Actions.

---

## v0.1.4

### Added

- **Interactive force-directed Memory Graph (Graph `4`)**: switch between `GRAPH` and `ENTITIES` modes with pan, zoom, node dragging, kind/app/text filters, implicit/explicit/declined/superseded toggles, neighbor focus dimming, and inline node inspector.
- **Gateway `/v1/graph/` endpoint**: builds explainable explicit relation edges plus implicit `similar`, `session`, `file`, and `project` links with zero LLM calls.

### Fixed & Performance

- **Intel UI layout overhaul**: cleaner responsive cards for Profile, Context, Review Queue, Relations, Documents, and Dreaming console.
- **Gateway hardening**: tightened scoping, dreaming worker safeguards, chunker bounds, and documentation.

### Verification and limits

- Release build, gateway tests, and desktop tests passed on GitHub Actions.

---

## v0.1.3

### Added

- **Intel view (`5`)**: profile (static/dynamic + buckets), organization/scope context editor, review queue (approve/decline), relations table, and indexed documents viewer.
- **Gateway intelligence layer (`mem0_ext`) & Postgres read-model**: bypasses upstream's 1000-row cap, adds `/v1/profile/`, `/v1/context/`, `/v1/documents/`, `/v1/relations/`, `/v1/review/`, `/v1/forget/`, `/v1/access/keys/`, and `/v1/audit/`.

### Fixed & Performance

- **WCAG contrast & layout budget fixes**: switched accent foreground selection to true WCAG contrast ratio, moved ambient effects to background layer, and tightened `fit_chars`/`truncate` budgets across all 6 themes.

### Verification and limits

- 46 gateway tests and 11 desktop tests passed; MSI + portable ZIP published via GitHub Actions.

---

## v0.1.2

### Added

- **Six live themes with eased transitions**: Graphite Sage, AMOLED Noir, Acrylic Glass (real Windows acrylic blur + custom hex accent), Sakura Blossom, Midnight Sapphire, and Cafe Ember, with toggleable ambient motion paused when hidden.
- **Startup update check popup**: checks GitHub Releases silently on launch with **LATER** and **SKIP** options.
- **Gateway embedding prioritization & kind inference**: priority queue for short search embeddings in `llm_proxy.py` and deterministic `metadata.kind` inference on ingest.

### Verification and limits

- Desktop tests, release build, and MSI packaging passed on GitHub Actions.

---

## v0.1.1

### Added

- **Desktop UX polish**: clipboard paste (`Ctrl+V` via `arboard`), inline settings validation, typed toast notifications with action buttons, first-run Settings focus flow, and copy confirmations.
- **Branded WiX v5 installer**: custom carbon/lime welcome, license, progress, finish, maintenance, and remove dialogs installing per-user to `%LOCALAPPDATA%\Programs\Mem0 Monitor`.

### Verification and limits

- Desktop tests, release build, and branded MSI + portable ZIP packaging passed on GitHub Actions.

---

## v0.1.0

### Added

- **Initial self-hosted Mem0 stack**: Docker Compose deployment (`mem0` OSS v2.2.1 pinned at `94c3fe9`, dashboard, pgvector Postgres, multi-key LLM/embedding fallback proxy), systemd FastAPI compatibility gateway, and `scripts/setup-vps.sh`.
- **Initial Mem0 Monitor desktop app**: native Rust/egui Windows x64 console with Overview, Memories, Requests, Entities, and Settings views, `--selftest` CLI mode, branded `.ico`/`VERSIONINFO`, WiX v5 installer, and GitHub Actions release pipeline.

---

## Version Matrix

| Date (UTC+7) | Desktop Tag | Gateway Ext | Commit / CI |
| :--- | :--- | :--- | :--- |
| 2026-12-29 | `v0.2.1` | `ext v1.3.2` | pending CI tag `v0.2.1` |
| 2026-12-25 | `v0.2.0` | `ext v1.3.1` | `b8ffb20` (CI `51721911846`) |
| 2026-12-25 | `v0.1.9` | `ext v1.3.0` | `875010c` (CI `51718476414`) |
| 2026-12-25 | `v0.1.8` | `ext v1.2.0` | `e8f09cd` (CI `51715215603`) |
| 2026-12-24 | `v0.1.7` (unchanged) | `ext v1.2.0` | `fe6a917`, `255b1d4` (VPS deploy) |
| 2026-12-23 | `v0.1.7` | `ext v1.1.1` | `81261d3`, `7dc08fa` (CI `51385549531`) |
| 2026-12-23 | `v0.1.6` | `ext v1.0.x` | `0dd3aad`, `fa9287d` (CI `51378927092`) |
| 2026-12-23 | `v0.1.5` | `ext v1.0.x` | `f37d9e6`, `2fc0400` (CI `51369690761`) |
| 2026-12-23 | `v0.1.4` | `ext v1.0.0` | `31cca4a`, `d357e52` (CI `51362286994`) |
| 2026-12-23 | `v0.1.3` | `ext v1.0.0` | `2cfa010`, `b2aa031` (CI `51345517582`) |
| 2026-12-23 | `v0.1.2` | gateway pre-ext | `1fe4f29`, `3aa844d` (CI `51322315140`) |
| 2026-12-20 | `v0.1.1` | gateway pre-ext | `b9207a2` (CI `50565659192`) |
| 2026-12-19 | `v0.1.0` | gateway pre-ext | `304534e`, `31a6ae5` (CI `50498373458`) |

## Intentionally Avoided Tradeoffs

- Auto-merge from dreaming worker, LLM rerankers, or LLM-generated graph edges (cost, latency, false-positive risk).
- Continuous background re-embedding, WebSocket real-time sync, or complex multi-tenant RBAC (VPS CPU/RAM load and bug surface).
- Extra desktop views beyond the 6 core views (UI complexity and layout regression risk).

## Release Checklist (Desktop + Gateway)

1. Bump `desktop/Cargo.toml` (+ `Cargo.lock`) and/or `gateway/mem0_ext/config.py` (`EXTENSION_VERSION`), move `Unreleased` items into a new `## vX.Y.Z` heading in `CHANGELOG.md`, and add a row to the Version Matrix.
2. Run checks:
   - `python -m pytest gateway/tests -q`
   - `cargo clippy --locked --manifest-path desktop/Cargo.toml --all-targets -- -D warnings`
   - `cargo test --locked --manifest-path desktop/Cargo.toml`
   - `cargo build --release --locked --manifest-path desktop/Cargo.toml`
3. If `gateway/` changed: back up `/data/mem0/{server.py,llm_proxy.py,mem0_ext/}`, deploy via non-sudo `/tmp/` staging + `py_compile`, restart `mem0-server.service` and `mem0-official-llm_proxy-1`, verify `/health`, and run `python gateway/tests/bench_accuracy.py --require-live`.
4. Commit, push `main`, and push tag `vX.Y.Z` for desktop releases (workflow generates `SHA256SUMS.txt` and formatted release notes from `CHANGELOG.md`).
