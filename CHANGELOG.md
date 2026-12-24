# Changelog & Version Matrix

Tracks **Mem0 Monitor (desktop)** and **Gateway Extensions (`mem0_ext`)** side by side so releases never drift.

## Version Matrix

| Date (UTC+7) | Desktop Tag | Gateway Ext | Commit / CI | Highlights |
| :--- | :--- | :--- | :--- | :--- |
| 2026-12-24 | `v0.1.7` (unchanged) | `ext v1.2.0` | `fe6a917` (VPS deploy) | `strict_workspace_scope` (`Noise@5` `31.11% -> 0.00%`), `kind_normalization` (`error_resolution` misclass `21.09% -> 0.00%`), `version_freshness` (`stale_demoted`), hybrid RRF short-token word boundaries + `_rrf_score` recency multiplier, `llm_proxy.py` `18s/45s/90s` failover bounds, `bench_accuracy.py` & `test_extensions_v12.py`. Active harnesses migrated to least-privilege `m0k_...` scoped keys (`read`, `write`, `user_id="rafly"`). |
| 2026-12-23 | `v0.1.7` | `ext v1.1.1` | `81261d3`, `7dc08fa` (CI `51385549531`) | `?id_prefix=` fast lookup, tightened `_STOPWORDS_HYBRID`, Antigravity MCP expanded to 5 tools (`search_memories`, `save_memory`, `get_memory`, `core_memory`, `reflect`), OpenCode/DSH v1.1 tool parity, Desktop Core Memory / Reflect / Bi-Temporal Validity UI. |
| 2026-12-23 | `v0.1.6` (unchanged) | `ext v1.1.0` | `0369e25` (VPS deploy) | Zero-LLM upgrades: `lexical_hybrid_fuse` (BM25 + RRF), bi-temporal `mem0_ext.memory_validity`, `CoreMemoryService`, deterministic `reflect_memories`, Progressive Disclosure (`-38.2%` chars). |
| 2026-12-23 | `v0.1.6` | `ext v1.0.x` | `0dd3aad`, `fa9287d` (CI `51378927092`) | Gateway `_prune_subsumed_clauses`, `llm_proxy.py` LRU+TTL embed cache (512, 600s), `MEM0_DREAMING_ENABLED=true`, desktop graph `NODE DETAIL` top-down clipping fix, airy layout + 22-sweep anti-overlap, tab transitions. |
| 2026-12-23 | `v0.1.5` | `ext v1.0.x` | `f37d9e6`, `2fc0400` (CI `51369690761`) | Native in-app updater (HTTPS GitHub allowlist + SHA-256 + `msiexec /i`), Access Keys / Audit Log UI, Memory CRUD + live semantic search + 2-step Forget, `LOCAL_EMBED_TIMEOUT` fix, `Dockerfile` upstream `main.py` copy (`linked_memory_ids`). |
| 2026-12-23 | `v0.1.4` | `ext v1.0.0` | `31cca4a`, `d357e52` | Interactive force-directed Memory Graph, Intel UI overhaul, security/scoping/dreaming hardening. |

## Intentionally Avoided Tradeoffs

Do not add these without a strong, measured reason:
- Auto-merge from dreaming worker, LLM rerankers, or LLM-generated graph edges (cost, latency, false-positive risk).
- Continuous background re-embedding, WebSocket real-time sync, or complex multi-tenant RBAC (VPS CPU/RAM load and bug surface).
- Extra desktop views beyond the 6 core views (UI complexity and layout regression risk).

## Release Checklist (Desktop + Gateway)

1. **Version alignment**: bump `desktop/Cargo.toml` (+ `Cargo.lock`) for desktop releases and `gateway/mem0_ext/config.py` (`EXTENSION_VERSION`) for gateway releases; record both side by side in the Version Matrix above.
2. **Automated checks**:
   - `python -m pytest gateway/tests -q`
   - `cargo clippy --manifest-path desktop/Cargo.toml --all-targets -- -D warnings`
   - `cargo test --locked --manifest-path desktop/Cargo.toml`
   - `cargo build --release --locked --manifest-path desktop/Cargo.toml` (for desktop releases)
3. **Gateway deploy (if `gateway/` changed)**:
   - Back up `/data/mem0/{server.py,llm_proxy.py,mem0_ext/}` into `/data/backups/mem0/pre-<ver>-<ts>/`.
   - Stage in non-sudo `/tmp/`, install with exact ownership (`user:user` gateway, `root:root` `llm_proxy.py`), `py_compile`, restart `mem0-server.service` and `mem0-official-llm_proxy-1`.
   - Verify `/health` `extensions_version`, `upstream: true`, `storage.extension_backend: "postgres"`.
   - Run `python gateway/tests/bench_accuracy.py --require-live` and verify `Noise@5 == 0%` and `error_resolution_misclass_pct == 0%`.
4. **Docs & Git**:
   - Sync `README.md` for new endpoints/env toggles and `MEM0_VPS.md` for operational evidence.
   - Commit with Conventional Commits (`git status --short` clean, no secrets), push `main`, and tag `vX.Y.Z` only when shipping a new desktop MSI/ZIP via `.github/workflows/release.yml`.
