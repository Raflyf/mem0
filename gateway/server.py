"""Gateway kompatibilitas REST Mem0 Platform di depan server resmi Mem0 OSS.

Arsitektur VPS:
- Server resmi Mem0 (repo mem0ai/mem0, folder ``server/``, tag v2.2.1) berjalan
  lewat Docker Compose di ``/data/mem0/official`` dengan Postgres + pgvector,
  Alembic, JWT admin, API key per-user, request log, entities, dan ``/configure``.
  API resmi mendengarkan di ``127.0.0.1:8888``.
- File ini adalah gateway ringan di port 8000 yang mempertahankan jalur REST ala
  Mem0 Platform (``/v1/...``, ``/v2/...``, ``/v3/...``) yang dipakai plugin coding
  agent (Antigravity/Codex/Cursor) dan dashboard web. Gateway tidak menyimpan
  memori atau vektor sendiri; semua operasi memori diteruskan ke API server resmi.

Environment:
  MEM0_SERVER_API_KEY     token klien wajib (sama dengan ADMIN_API_KEY server resmi)
  MEM0_UPSTREAM_URL       default http://127.0.0.1:8888
  MEM0_UPSTREAM_API_KEY   default sama dengan MEM0_SERVER_API_KEY
  MEM0_HISTORY_DB_PATH    default /data/mem0/official/history/history.db
  MEM0_UPSTREAM_TIMEOUT   default 110 detik
"""
from __future__ import annotations

import asyncio
import concurrent.futures
import hmac
import json
import logging
import math
import os
import re
import sqlite3
import sys
import threading
import time
import uuid
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Dict, Iterable, List, Optional

import httpx
from fastapi import Body, Depends, FastAPI, HTTPException, Query, Request, Response
from fastapi.middleware.gzip import GZipMiddleware
from fastapi.responses import JSONResponse

# Local extension package (copied next to server.py on the VPS).
_BASE_DIR = Path(__file__).resolve().parent
if str(_BASE_DIR) not in sys.path:
    sys.path.insert(0, str(_BASE_DIR))

from mem0_ext import config as ext_config  # noqa: E402
from mem0_ext.documents import DocumentError, DocumentService  # noqa: E402
from mem0_ext.graph import build_graph  # noqa: E402
from mem0_ext.intelligence import (  # noqa: E402
    ContextService,
    CoreMemoryService,
    DreamingWorker,
    RelationService,
    apply_version_freshness,
    audit,
    build_profile,
    is_valid_at,
    lexical_hybrid_fuse,
    list_audit,
    normalize_memory_kind,
    reflect_memories,
    shingle_jaccard,
)
from mem0_ext.security import KeyService, has_scope, master_principal  # noqa: E402
from mem0_ext.storage import EmbedderClient, ExtensionStore, now_iso  # noqa: E402

LOG = logging.getLogger("mem0-gateway")
logging.basicConfig(level=os.environ.get("MEM0_LOG_LEVEL", "INFO"))

API_TOKEN = os.environ["MEM0_SERVER_API_KEY"]
UPSTREAM_URL = os.environ.get("MEM0_UPSTREAM_URL", "http://127.0.0.1:8888").rstrip("/")
UPSTREAM_API_KEY = os.environ.get("MEM0_UPSTREAM_API_KEY", API_TOKEN)
HISTORY_DB_PATH = os.environ.get("MEM0_HISTORY_DB_PATH", "/data/mem0/official/history/history.db")
UPSTREAM_TIMEOUT = float(os.environ.get("MEM0_UPSTREAM_TIMEOUT", "110"))
ALL_MEMORIES_LIMIT = 1000
APP_VERSION = "2.2.1-official"
EXTENSIONS_VERSION = ext_config.EXTENSION_VERSION
FEATURES = [
    "read_model",
    "profile",
    "context",
    "search_enrichment",
    "hybrid_memory_search",
    "kind_normalization",
    "version_freshness",
    "strict_workspace_scope",
    "bi_temporal",
    "core_memory",
    "reflect",
    "semantic_forget",
    "relations",
    "review_queue",
    "documents",
    "hybrid_search",
    "scoped_keys",
    "audit",
    "dreaming",
    "graph",
]
DB_DSN = (
    os.environ.get("MEM0_DB_DSN")
    or os.environ.get("MEM0_PG_DSN")
    or ""
).strip()

# /v1/ping, /v1/stats, dan add dengan infer=true semuanya butuh ringkasan
# konfigurasi upstream. Tanpa cache, tiap panggilan menulis baris /configure
# baru ke request log resmi dan membuat dashboard tampak seperti polling.
CONFIG_CACHE_TTL = float(os.environ.get("MEM0_CONFIG_CACHE_TTL", "900"))
_config_summary_cache: Dict[str, Any] = {}
_config_summary_cached_at = 0.0
_config_summary_lock = threading.Lock()

# Gateway-owned extension storage. Postgres is preferred; SQLite is a
# development/outage fallback so the gateway never fails to boot.
_ext_store = ExtensionStore(DB_DSN)
_embedder = EmbedderClient()
_documents = DocumentService(_ext_store, _embedder)
_context = ContextService(_ext_store)
_core_memory = CoreMemoryService(_ext_store)
_relations = RelationService(_ext_store)
_keys = KeyService(_ext_store, API_TOKEN)
_dreaming: Optional[DreamingWorker] = None

_read_cache_lock = threading.Lock()
_read_fetch_lock = threading.Lock()
_read_cache_items: List[Dict[str, Any]] = []
_read_cache_at = 0.0
_read_cache_source = "none"
_read_cache_error: Optional[str] = None
_profile_cache_lock = threading.Lock()
_profile_cache: Dict[str, Dict[str, Any]] = {}
_ADD_EXECUTOR = concurrent.futures.ThreadPoolExecutor(
    max_workers=max(2, min(16, int(os.environ.get("MEM0_ADD_WORKERS", "8")))),
    thread_name_prefix="mem0-add",
)
_VALID_ID_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._:@-]{0,159}$")

# ---------------------------------------------------------------------------
# Scope kanonik: nama jelas (user/proyek/harness/pekerjaan), bukan angka/hash
# ---------------------------------------------------------------------------
CANONICAL_USER_ID = "rafly"
WORKSPACE_APP_ID = "rafly-workspace"
_WILDCARD_RE = re.compile(r"^\*+$")

USER_ID_ALIASES: Dict[str, str] = {
    "user_e82e08f590f5": CANONICAL_USER_ID,
    "12763525": CANONICAL_USER_ID,
    "12758049": CANONICAL_USER_ID,
    "12763252": "mem0-cloud-demo",
}

# raw app_id (basename workspace / remote owner-repo) -> nama proyek/work kanonik
APP_ID_ALIASES: Dict[str, str] = {
    "project": WORKSPACE_APP_ID,
    "raflyf-chat-bot": "chat-bot-rebuild",
    "chat-bot": "chat-bot-rebuild",
    "raflyf-raflyfporto": "porto-migrasi",
    "rafly-firmansyah-portfolio": "porto-migrasi",
    "raflyf-agx-agent": "agx",
    "raflyf-fotokitablur": "foto_kita_blur_rebuild",
    "raflyf-livelydesk": "LivelyDesk",
    "raflyf-openplagiarismchecker": "plagiarism_checker",
    "raflyf-laser_pointer_ppt": "pointer_PPT",
    "raflyf-raflyf": "Raflyf",
    "raflyf-rusthop": "RustHop",
    "raflyf-snapgent-connector-rebuild": "snapgent-connector-main-rebuild-rust",
    "raflyf-solar_system": "solarsistem",
    "raflyf-transparentbar": "transparentbar",
    "raflyf-wallpaperlive": "WallpaperLive",
    "raflyf-webcoklat": "webcoklat",
}

AGENT_ID_ALIASES: Dict[str, str] = {
    "1268570": "cloud-import",
    "1268572": "cloud-import",
}

HARNESS_BY_APPLICATION: Dict[str, str] = {
    "antigravity": "antigravity",
    "codex": "codex",
    "cursor": "cursor",
    "claude-code": "claude-code",
    "opencode": "opencode",
    "dsh": "dsh",
}

HARNESS_BY_SOURCE: Dict[str, str] = {
    "antigravity_plugin": "antigravity",
    "codex_plugin": "codex",
    "cursor_plugin": "cursor",
    "claude_code_plugin": "claude-code",
    "opencode": "opencode",
    "opencode_plugin": "opencode",
    "pre-compaction": "opencode",
    "deepseek_harness": "dsh",
    "video-studio-sync": "sync",
    "video_studio_sync": "sync",
    "cloud-import": "cloud-import",
    "vps-import": "vps-import",
}

LIVE_HARNESSES = {"opencode", "antigravity", "codex", "cursor", "claude-code", "dsh"}
WORK_LABEL_HARNESSES = LIVE_HARNESSES | {"sync"}


def _alias_user(value: Any) -> Any:
    if not isinstance(value, str):
        return value
    raw = value.strip()
    if not raw or _WILDCARD_RE.fullmatch(raw):
        return raw
    return USER_ID_ALIASES.get(raw, raw)


def _alias_app(value: Any) -> Any:
    if not isinstance(value, str):
        return value
    raw = value.strip()
    if not raw or _WILDCARD_RE.fullmatch(raw):
        return raw
    return APP_ID_ALIASES.get(raw.lower(), raw)


def _alias_agent(value: Any) -> Any:
    if not isinstance(value, str):
        return value
    raw = value.strip()
    if not raw or _WILDCARD_RE.fullmatch(raw):
        return raw
    return AGENT_ID_ALIASES.get(raw, raw)


_KIND_RULES = (
    (
        "error_resolution",
        re.compile(
            r"\b(?:error|exception|traceback|panic|failed|failure|bug|root\s+cause|fix(?:ed)?|perbaikan|gagal|regression)\b",
            re.IGNORECASE,
        ),
    ),
    (
        "decision",
        re.compile(
            r"\b(?:decision|decided|architecture|chose|chosen|keputusan|dipilih|trade-?off|constraint)\b",
            re.IGNORECASE,
        ),
    ),
    (
        "implementation",
        re.compile(
            r"\b(?:implemented|added|created|updated|configured|deployed|refactored|migrated|built)\b",
            re.IGNORECASE,
        ),
    ),
    (
        "verification",
        re.compile(
            r"\b(?:verified|tested|passed|validated|confirmed|checked)\b",
            re.IGNORECASE,
        ),
    ),
)


def _infer_kind(messages: Any, metadata: Dict[str, Any]) -> str:
    """Klasifikasi deterministik saat plugin tidak mengirim metadata.kind.

    Aturan dan urutannya sama dengan adapter OpenCode (`classifyCaptureKind`):
    error_resolution -> decision -> implementation -> verification ->
    project_learning. Capture khusus memakai kind eksplisit dari mode-nya.
    """
    mode = str(metadata.get("capture_mode") or "").strip().lower()
    if mode == "session_digest":
        return "session_summary"
    if mode == "self_learning":
        return "error_resolution"

    parts: List[str] = []
    if isinstance(messages, str):
        parts.append(messages)
    elif isinstance(messages, list):
        for msg in messages:
            if isinstance(msg, dict) and isinstance(msg.get("content"), str):
                parts.append(msg["content"])
    elif isinstance(messages, dict) and isinstance(messages.get("content"), str):
        parts.append(messages["content"])
    text = "\n".join(parts)
    for kind, pattern in _KIND_RULES:
        if pattern.search(text):
            return kind
    return "project_learning"


def _ensure_metadata_kind(messages: Any, metadata: Dict[str, Any]) -> bool:
    if str(metadata.get("kind") or "").strip():
        return False
    metadata["kind"] = _infer_kind(messages, metadata)
    return True


def _message_body_kind(body: Dict[str, Any]) -> bool:
    """Lengkapi metadata.kind pada payload add resmi (`POST /memories`)."""
    messages = body.get("messages")
    if messages is None and isinstance(body.get("text"), str):
        messages = body["text"]
    if not messages:
        return False
    metadata = body.get("metadata") if isinstance(body.get("metadata"), dict) else None
    probe = dict(metadata or {})
    if str(probe.get("kind") or "").strip():
        return False
    if metadata is None:
        metadata = {}
        body["metadata"] = metadata
    return _ensure_metadata_kind(messages, metadata)


def _harness_from_request(request: Request, metadata: Dict[str, Any], body: Dict[str, Any]) -> str:
    for candidate in (metadata.get("source"), body.get("source")):
        if isinstance(candidate, str) and candidate.strip():
            mapped = HARNESS_BY_SOURCE.get(candidate.strip().lower())
            if mapped:
                return mapped
    application = (request.headers.get("x-application") or "").strip().lower()
    return HARNESS_BY_APPLICATION.get(application, "")


def _map_condition_values(value: Any, mapper) -> Any:
    if isinstance(value, str):
        return mapper(value)
    if isinstance(value, list):
        return [mapper(item) if isinstance(item, str) else item for item in value]
    if isinstance(value, dict):
        mapped: Dict[str, Any] = {}
        for operator, target in value.items():
            if operator in ("eq", "ne") and isinstance(target, str):
                mapped[operator] = mapper(target)
            elif operator in ("in", "nin") and isinstance(target, list):
                mapped[operator] = [mapper(item) if isinstance(item, str) else item for item in target]
            else:
                mapped[operator] = target
        return mapped
    return value


def _canonicalize_filter_node(node: Any) -> Any:
    if isinstance(node, list):
        return [_canonicalize_filter_node(item) for item in node]
    if not isinstance(node, dict):
        return node
    rest: Dict[str, Any] = {}
    run_alternatives: List[Any] = []
    for key, value in node.items():
        if key in ("AND", "OR", "NOT"):
            rest[key] = _canonicalize_filter_node(value)
        elif key == "metadata" and isinstance(value, dict):
            rest[key] = _canonicalize_filter_node(value)
        elif key == "user_id":
            rest[key] = _map_condition_values(value, _alias_user)
        elif key == "app_id":
            rest[key] = _map_condition_values(value, _alias_app)
        elif key == "agent_id":
            rest[key] = _map_condition_values(value, _alias_agent)
        elif key == "run_id" and isinstance(value, str) and value.strip():
            raw_run = value.strip()
            # run_id kanonik = label pekerjaan; id sesi asli disimpan di session_id.
            run_alternatives.append({"OR": [{"run_id": raw_run}, {"session_id": raw_run}]})
        else:
            rest[key] = value
    parts: List[Any] = []
    if rest:
        parts.append(rest)
    parts.extend(run_alternatives)
    if not parts:
        return {}
    if len(parts) == 1:
        return parts[0]
    return {"AND": parts}


def _is_workspace_app(value: Any) -> bool:
    if isinstance(value, str):
        return _alias_app(value) == WORKSPACE_APP_ID
    if isinstance(value, dict) and isinstance(value.get("eq"), str):
        return _alias_app(value["eq"]) == WORKSPACE_APP_ID
    return False


def _expand_workspace_app(node: Any, preserve_app_id: Optional[str] = None) -> Any:
    """Buka filter rafly-workspace lintas proyek hanya jika diaktifkan eksplisit."""
    if not ext_config.EXPAND_WORKSPACE_APP:
        return node
    if isinstance(node, list):
        items = [_expand_workspace_app(item, preserve_app_id) for item in node]
        return [item for item in items if item != {}]
    if not isinstance(node, dict):
        return node
    expanded: Dict[str, Any] = {}
    for key, value in node.items():
        if key == "app_id" and _is_workspace_app(value) and preserve_app_id != WORKSPACE_APP_ID:
            continue
        if key in ("AND", "OR", "NOT", "metadata"):
            child = _expand_workspace_app(value, preserve_app_id)
            if child == {} or child == []:
                continue
            expanded[key] = child
        else:
            expanded[key] = value
    return expanded


def _canonicalize_filters(filters: Any, *, preserve_app_id: Optional[str] = None) -> Any:
    """Petakan alias scope lama ke nama kanonik dan buka scope workspace-root."""
    if not isinstance(filters, dict) or not filters:
        return filters if isinstance(filters, dict) else {}
    return _expand_workspace_app(_canonicalize_filter_node(filters), preserve_app_id=preserve_app_id)


_LEGACY_HASH_AGENT_RE = re.compile(r"^(?:local-.+-[0-9a-f]{10}|[A-Za-z0-9_.-]+-[0-9a-f]{10})$")
_SESSION_ID_RE = re.compile(
    r"^(?:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"
    r"|ses_[A-Za-z0-9_]+|sess[_-][A-Za-z0-9_-]+|\d+)$",
    re.IGNORECASE,
)


def _is_session_id(value: Any) -> bool:
    return isinstance(value, str) and bool(_SESSION_ID_RE.match(value.strip()))


def _canonical_agent_id(raw: Any, harness: str) -> str:
    """Agent scope = nama harness; alias angka lama tetap dipetakan."""
    value = raw.strip() if isinstance(raw, str) else ""
    if value and not _WILDCARD_RE.fullmatch(value):
        if value in AGENT_ID_ALIASES:
            return AGENT_ID_ALIASES[value]
        if not _LEGACY_HASH_AGENT_RE.match(value):
            return value
    return harness or "api"

app = FastAPI(
    title="Mem0 VPS Gateway (Official OSS Server)",
    description=(
        "Gateway kompatibilitas jalur REST Mem0 Platform di depan server resmi "
        "Mem0 OSS (mem0ai/mem0 server/, v2.2.1)."
    ),
    version=APP_VERSION,
)
app.add_middleware(GZipMiddleware, minimum_size=1024)

_client = httpx.Client(
    base_url=UPSTREAM_URL,
    timeout=httpx.Timeout(UPSTREAM_TIMEOUT, connect=5.0),
)
_events_lock = threading.Lock()
_events: Dict[str, Dict[str, Any]] = {}
_MAX_EVENTS = 500
_ADD_SEMAPHORE = threading.BoundedSemaphore(max(1, int(os.environ.get("MEM0_UPSTREAM_ADD_CONCURRENCY", "4"))))
_HOP_BY_HOP_HEADERS = {
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "trailers",
    "transfer-encoding",
    "upgrade",
    "host",
    "content-length",
    "content-encoding",
    "accept-encoding",
}


# ---------------------------------------------------------------------------
# Auth gateway
# ---------------------------------------------------------------------------

def _request_api_token(request: Request) -> str:
    auth = request.headers.get("authorization", "")
    xkey = request.headers.get("x-api-key", "")
    if auth.lower().startswith("token "):
        return auth[6:].strip()
    if auth.lower().startswith("bearer "):
        return auth[7:].strip()
    if xkey:
        return xkey.strip()
    return ""


def verify_auth(request: Request):
    token = _request_api_token(request)
    principal = _keys.authenticate(token)
    if not principal:
        raise HTTPException(status_code=401, detail="Invalid or missing API key")
    request.state.principal = principal


def _principal(request: Request) -> Dict[str, Any]:
    value = getattr(request.state, "principal", None)
    if isinstance(value, dict):
        return value
    # Every route that needs a principal declares Depends(verify_auth). Falling
    # back to master here would silently bypass authentication if one did not.
    raise HTTPException(status_code=401, detail="Invalid or missing API key")


def _enforce_scope(principal: Dict[str, Any], scope: str) -> None:
    if not has_scope(principal, scope):
        raise HTTPException(status_code=403, detail=f"API key is missing the '{scope}' scope")


def _validate_path_id(value: str, label: str = "id") -> str:
    clean = str(value or "").strip()
    if not _VALID_ID_RE.match(clean) or ".." in clean:
        raise HTTPException(status_code=400, detail=f"Invalid {label}")
    return clean


def _require_admin(principal: Dict[str, Any]) -> None:
    if not (principal.get("master") or has_scope(principal, "admin")):
        raise HTTPException(status_code=403, detail="This endpoint requires an admin or master key")


def _require_global_admin(principal: Dict[str, Any]) -> None:
    if principal.get("master"):
        return
    if has_scope(principal, "admin") and not principal.get("user_id") and not principal.get("app_id"):
        return
    raise HTTPException(status_code=403, detail="This endpoint requires an unscoped admin or master key")


def _principal_constraints(principal: Dict[str, Any]) -> Dict[str, str]:
    out: Dict[str, str] = {}
    if principal.get("user_id"):
        out["user_id"] = str(_alias_user(str(principal["user_id"])))
    if principal.get("app_id"):
        out["app_id"] = _alias_app(str(principal["app_id"]))
    return out


def _assert_principal_scope(
    principal: Dict[str, Any],
    *,
    user_id: Optional[str] = None,
    app_id: Optional[str] = None,
    require_present: bool = False,
) -> None:
    """Reject explicit or missing scope values outside a scoped key's grant."""
    p_user = str(_alias_user(str(principal["user_id"]))) if principal.get("user_id") else None
    p_app = _alias_app(str(principal["app_id"])) if principal.get("app_id") else None
    req_user = str(_alias_user(str(user_id))) if user_id else None
    req_app = _alias_app(str(app_id)) if app_id else None
    if p_user:
        if (require_present and not req_user) or (req_user and p_user != req_user):
            raise HTTPException(status_code=403, detail="API key is restricted to another user_id")
    if p_app:
        if (require_present and not req_app) or (req_app and p_app != req_app):
            raise HTTPException(status_code=403, detail="API key is restricted to another app_id")


def _assert_memory_access(principal: Dict[str, Any], item: Dict[str, Any]) -> None:
    if principal.get("master"):
        return
    md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
    user_id = item.get("user_id") or md.get("user_id")
    app_id = item.get("app_id") or md.get("app_id")
    _assert_principal_scope(
        principal,
        user_id=str(user_id) if user_id else None,
        app_id=str(app_id) if app_id else None,
        require_present=True,
    )


def _filter_principal_items(items: List[Dict[str, Any]], principal: Dict[str, Any]) -> List[Dict[str, Any]]:
    if principal.get("master"):
        return items
    out: List[Dict[str, Any]] = []
    for item in items:
        try:
            _assert_memory_access(principal, item)
        except HTTPException:
            continue
        out.append(item)
    return out


def _accessible_memory(memory_id: str, principal: Dict[str, Any]) -> Dict[str, Any]:
    safe_id = _validate_path_id(memory_id, "memory_id")
    res = _upstream("GET", f"/memories/{safe_id}")
    if res is None or res == {}:
        raise HTTPException(status_code=404, detail="Memory not found")
    item = _normalize_memory(res)
    _assert_memory_access(principal, item)
    return item


# ---------------------------------------------------------------------------
# Upstream resmi
# ---------------------------------------------------------------------------

def _sanitize_detail(value: Any) -> str:
    if isinstance(value, str):
        return value.strip()[:600]
    try:
        return json.dumps(value, ensure_ascii=False)[:600]
    except Exception:
        return str(value)[:600]


def _extract_error_detail(resp: httpx.Response) -> str:
    try:
        payload = resp.json()
    except ValueError:
        return (resp.text or f"HTTP {resp.status_code}").strip()[:600]
    if isinstance(payload, dict):
        for key in ("detail", "error", "message"):
            if payload.get(key) is not None:
                return _sanitize_detail(payload[key])
    return _sanitize_detail(payload)


def _upstream(
    method: str,
    path: str,
    *,
    params: Optional[Dict[str, Any]] = None,
    json_body: Optional[Any] = None,
    timeout: Optional[float] = None,
) -> Any:
    headers = {"X-API-Key": UPSTREAM_API_KEY, "Accept": "application/json"}
    try:
        resp = _client.request(
            method,
            path,
            params=params,
            json=json_body,
            headers=headers,
            timeout=UPSTREAM_TIMEOUT if timeout is None else timeout,
        )
    except httpx.TimeoutException:
        raise HTTPException(status_code=504, detail="Server Mem0 resmi tidak merespons (timeout).")
    except httpx.HTTPError as exc:
        raise HTTPException(
            status_code=502,
            detail=f"Server Mem0 resmi tidak dapat dihubungi: {type(exc).__name__}",
        )
    if resp.status_code >= 400:
        detail = _extract_error_detail(resp)
        if resp.status_code in (401, 403):
            raise HTTPException(status_code=502, detail=f"Autentikasi gateway ke server resmi gagal: {detail}")
        if 400 <= resp.status_code < 500:
            raise HTTPException(status_code=resp.status_code, detail=detail)
        raise HTTPException(status_code=502, detail=f"Server Mem0 resmi error ({resp.status_code}): {detail}")
    if resp.status_code == 204 or not resp.content:
        return {}
    try:
        return resp.json()
    except ValueError:
        return resp.text


def _invalidate_config_summary() -> None:
    global _config_summary_cached_at
    with _config_summary_lock:
        _config_summary_cache.clear()
        _config_summary_cached_at = 0.0


def _upstream_config_summary(*, force: bool = False) -> Dict[str, Any]:
    global _config_summary_cached_at
    now = time.monotonic()
    if not force:
        with _config_summary_lock:
            if (
                _config_summary_cache
                and (now - _config_summary_cached_at) < CONFIG_CACHE_TTL
            ):
                return dict(_config_summary_cache)
    summary: Dict[str, Any] = {}
    try:
        cfg = _upstream("GET", "/configure", timeout=10)
    except HTTPException:
        # Upstream sementara gagal: pakai ringkasan terakhir yang masih valid
        # agar ping/stats/add tidak ikut gagal hanya karena metadata config.
        with _config_summary_lock:
            return dict(_config_summary_cache)
    if not isinstance(cfg, dict):
        return summary
    llm = cfg.get("llm") if isinstance(cfg.get("llm"), dict) else {}
    embedder = cfg.get("embedder") if isinstance(cfg.get("embedder"), dict) else {}
    vector = cfg.get("vector_store") if isinstance(cfg.get("vector_store"), dict) else {}
    llm_cfg = llm.get("config") if isinstance(llm.get("config"), dict) else {}
    emb_cfg = embedder.get("config") if isinstance(embedder.get("config"), dict) else {}
    vec_cfg = vector.get("config") if isinstance(vector.get("config"), dict) else {}
    if llm_cfg.get("model"):
        summary["llm_model"] = str(llm_cfg["model"])
    if emb_cfg.get("model"):
        summary["embedder_model"] = str(emb_cfg["model"])
    if vec_cfg.get("collection_name"):
        summary["collection"] = str(vec_cfg["collection_name"])
    if vec_cfg.get("embedding_model_dims") is not None:
        try:
            summary["embedding_dims"] = int(vec_cfg["embedding_model_dims"])
        except (TypeError, ValueError):
            pass
    with _config_summary_lock:
        _config_summary_cache.clear()
        _config_summary_cache.update(summary)
        _config_summary_cached_at = time.monotonic()
    return dict(summary)


# ---------------------------------------------------------------------------
# Normalisasi & helper memori
# ---------------------------------------------------------------------------

def _normalize_memory(item: Any) -> Dict[str, Any]:
    if not isinstance(item, dict):
        return {"id": "", "memory": ""}
    out = dict(item)
    md = out.get("metadata")
    if not isinstance(md, dict):
        md = {}
    # Promosikan field yang dipakai plugin/dashboard dari metadata ke top-level.
    app_id = md.get("app_id")
    if app_id and not out.get("app_id"):
        out["app_id"] = app_id
    source = md.get("source")
    if source and not out.get("source"):
        out["source"] = source
    categories = md.get("categories")
    if categories and not out.get("categories"):
        out["categories"] = categories
    if ext_config.NORMALIZE_MEMORY_KIND:
        raw_kind = str(md.get("kind") or md.get("type") or "").strip()
        text = str(out.get("memory") or md.get("data") or "")
        norm_kind = normalize_memory_kind(text, raw_kind)
        if norm_kind and norm_kind != raw_kind.lower():
            md_copy = dict(md)
            if raw_kind and not md_copy.get("raw_kind"):
                md_copy["raw_kind"] = raw_kind
            md_copy["kind"] = norm_kind
            out["metadata"] = md_copy
    return out


def _upstream_all_memories() -> List[Dict[str, Any]]:
    """Legacy fallback: upstream list is capped at 1000 by Mem0 OSS."""
    data = _upstream("GET", "/memories", params={"top_k": ALL_MEMORIES_LIMIT})
    raw = data.get("results", []) if isinstance(data, dict) else []
    if not isinstance(raw, list):
        return []
    return [_normalize_memory(item) for item in raw if isinstance(item, dict)]


def _invalidate_read_cache() -> None:
    global _read_cache_at
    with _read_cache_lock:
        _read_cache_at = 0.0
        _read_cache_items.clear()
    with _profile_cache_lock:
        _profile_cache.clear()


def _is_internal_memory(item: Dict[str, Any]) -> bool:
    md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
    return (
        str(item.get("agent_id") or md.get("agent_id") or "") == "mem0-docs"
        or str(md.get("doc_kind") or "") == "chunk"
        or str(md.get("internal") or "").lower() == "true"
    )


def _read_all_memories(*, force: bool = False) -> List[Dict[str, Any]]:
    """Return all memories through the SQL read-model (no 1000 cap) with cache.

    If Postgres is not configured or a query fails, the function falls back to
    the upstream API and records the reason in health/stats.  The returned
    objects use the gateway-normalized shape (metadata + promoted app_id).
    """
    global _read_cache_items, _read_cache_at, _read_cache_source, _read_cache_error
    now = time.monotonic()
    with _read_cache_lock:
        if (
            not force
            and _read_cache_at
            and (now - _read_cache_at) < ext_config.READ_CACHE_TTL
        ):
            return list(_read_cache_items)
    with _read_fetch_lock:
        now = time.monotonic()
        with _read_cache_lock:
            if (
                not force
                and _read_cache_at
                and (now - _read_cache_at) < ext_config.READ_CACHE_TTL
            ):
                return list(_read_cache_items)
        items: List[Dict[str, Any]] = []
        source = "upstream"
        error: Optional[str] = None
        if _ext_store.is_postgres:
            try:
                raw = _ext_store.read_memories() or []
                items = [_normalize_memory(item) for item in raw if isinstance(item, dict)]
                source = "postgres"
            except Exception as exc:  # pragma: no cover - requires DB outage
                error = f"{type(exc).__name__}: {str(exc)[:180]}"
                LOG.warning("read-model failed, falling back to upstream: %s", error)
        if source != "postgres":
            try:
                items = _upstream_all_memories()
                source = "upstream-capped"
            except HTTPException as exc:
                error = f"upstream: {_sanitize_detail(exc.detail)}"
                LOG.warning("upstream list failed: %s", error)
                items = []
        items = [item for item in items if not _is_internal_memory(item)]
        with _read_cache_lock:
            _read_cache_items = items
            _read_cache_at = time.monotonic()
            _read_cache_source = source
            _read_cache_error = error
        return list(items)


def _read_model_health() -> Dict[str, Any]:
    with _read_cache_lock:
        return {
            "enabled": _ext_store.is_postgres,
            "source": _read_cache_source,
            "cached_items": len(_read_cache_items),
            "cache_ttl_seconds": ext_config.READ_CACHE_TTL,
            "error": _read_cache_error or _ext_store.db_error,
        }


def _find_memory(memory_id: str) -> Optional[Dict[str, Any]]:
    for item in _read_all_memories():
        if str(item.get("id") or "") == str(memory_id):
            return item
    return None


def _memory_map() -> Dict[str, Dict[str, Any]]:
    return {str(item.get("id")): item for item in _read_all_memories() if item.get("id")}


def _sort_by_time_desc(items: Iterable[Dict[str, Any]]) -> List[Dict[str, Any]]:
    def key(item: Dict[str, Any]) -> str:
        return str(item.get("updated_at") or item.get("created_at") or "")

    return sorted(items, key=key, reverse=True)


def _flatten_memory(item: Dict[str, Any]) -> Dict[str, Any]:
    flat: Dict[str, Any] = {}
    md = item.get("metadata")
    if isinstance(md, dict):
        flat.update(md)
    for key, value in item.items():
        if key in ("metadata", "score_details"):
            continue
        if value is not None:
            flat[key] = value
    return flat


def _as_number(value: Any) -> Optional[float]:
    if isinstance(value, bool):
        return None
    try:
        return float(value)
    except (TypeError, ValueError):
        return None


def _match_condition(flat: Dict[str, Any], key: str, cond: Any) -> bool:
    value = flat.get(key)
    if isinstance(cond, dict):
        for op, target in cond.items():
            if op == "contains":
                if isinstance(value, list):
                    if not any(str(x) == str(target) or str(target) in str(x) for x in value):
                        return False
                elif value is None:
                    return False
                elif str(target).lower() not in str(value).lower():
                    # pgvector memakai substring case-sensitive; nilai teks tetap
                    # dianggap cocok bila substring persis ada.
                    if str(target) not in str(value):
                        return False
            elif op == "icontains":
                if isinstance(value, list):
                    if not any(str(target).lower() in str(x).lower() for x in value):
                        return False
                elif value is None or str(target).lower() not in str(value).lower():
                    return False
            elif op == "eq":
                if _as_number(value) is not None and _as_number(target) is not None:
                    if _as_number(value) != _as_number(target):
                        return False
                elif str(value) != str(target):
                    return False
            elif op == "ne":
                if _as_number(value) is not None and _as_number(target) is not None:
                    if _as_number(value) == _as_number(target):
                        return False
                elif str(value) == str(target):
                    return False
            elif op in ("gt", "gte", "lt", "lte"):
                left, right = _as_number(value), _as_number(target)
                if left is None or right is None:
                    return False
                if op == "gt" and not left > right:
                    return False
                if op == "gte" and not left >= right:
                    return False
                if op == "lt" and not left < right:
                    return False
                if op == "lte" and not left <= right:
                    return False
            elif op == "in":
                if not isinstance(target, list) or str(value) not in [str(x) for x in target]:
                    return False
            elif op == "nin":
                if isinstance(target, list) and str(value) in [str(x) for x in target]:
                    return False
            else:
                return False
        return True
    if cond == "*":
        return value is not None
    if isinstance(cond, list):
        return value is not None and str(value) in [str(x) for x in cond]
    if isinstance(cond, bool):
        return value is cond
    if value is None:
        return False
    left, right = _as_number(value), _as_number(cond)
    if left is not None and right is not None and isinstance(value, (int, float)) and not isinstance(value, bool):
        return left == right
    return str(value) == str(cond)


def _matches(flat: Dict[str, Any], flt: Any) -> bool:
    if not isinstance(flt, dict) or not flt:
        return True
    for key, value in flt.items():
        if key == "AND":
            if not isinstance(value, list) or not all(_matches(flat, item) for item in value):
                return False
        elif key == "OR":
            if not isinstance(value, list) or not any(_matches(flat, item) for item in value):
                return False
        elif key == "NOT":
            if isinstance(value, list) and any(_matches(flat, item) for item in value):
                return False
        elif key == "metadata" and isinstance(value, dict):
            for mk, mv in value.items():
                if not _match_condition(flat, mk, mv):
                    return False
        elif not _match_condition(flat, key, value):
            return False
    return True


def _extract_scope(body: Dict[str, Any]) -> Dict[str, str]:
    out: Dict[str, str] = {}
    for key in ("user_id", "agent_id", "run_id"):
        value = body.get(key)
        if isinstance(value, str) and value.strip():
            out[key] = value.strip()
    filters = body.get("filters")
    if isinstance(filters, dict):
        stack = [filters]
        while stack:
            node = stack.pop()
            if not isinstance(node, dict):
                continue
            for key in ("user_id", "agent_id", "run_id"):
                value = node.get(key)
                if key not in out and isinstance(value, str) and value.strip():
                    out[key] = value.strip()
            for op in ("AND", "OR", "NOT"):
                if isinstance(node.get(op), list):
                    stack.extend(item for item in node[op] if isinstance(item, dict))
    return out


def _clamp_limit(raw: Any, default: int = 200, maximum: int = 1000) -> int:
    try:
        val = int(raw)
    except (TypeError, ValueError):
        val = default
    return max(1, min(maximum, val))


def _facets(items: List[Dict[str, Any]], key: str) -> List[Dict[str, Any]]:
    counter = Counter(str(item[key]) for item in items if item.get(key))
    return [
        {"id": k, "count": v}
        for k, v in sorted(counter.items(), key=lambda kv: (-kv[1], kv[0]))
    ]


def _recent_history(limit: int) -> List[Dict[str, Any]]:
    if not os.path.exists(HISTORY_DB_PATH):
        return []
    try:
        con = sqlite3.connect(f"file:{HISTORY_DB_PATH}?mode=ro", uri=True, timeout=3)
        con.row_factory = sqlite3.Row
        rows = con.execute(
            """
            SELECT id, memory_id, old_memory, new_memory, event, created_at, updated_at
            FROM history
            ORDER BY COALESCE(updated_at, created_at) DESC
            LIMIT ?
            """,
            (limit,),
        ).fetchall()
        con.close()
        return [dict(r) for r in rows]
    except Exception:
        return []


def _set_event(event_id: str, payload: Dict[str, Any]) -> None:
    with _events_lock:
        _events[event_id] = payload
        if len(_events) > _MAX_EVENTS:
            for old_key in list(_events.keys()):
                if len(_events) <= _MAX_EVENTS:
                    break
                if old_key != event_id and _events.get(old_key, {}).get("status") != "PENDING":
                    _events.pop(old_key, None)


def _remember_event(event_id: str, results: List[Any]) -> None:
    _set_event(event_id, {"id": event_id, "status": "SUCCEEDED", "results": results})


def _extract_linked_map(result_list: List[Any]) -> Dict[str, List[str]]:
    linked: Dict[str, List[str]] = {}
    for item in result_list:
        if not isinstance(item, dict):
            continue
        mid = str(item.get("id") or "")
        if not mid:
            continue
        values: List[Any] = []
        raw = item.get("linked_memory_ids")
        if isinstance(raw, list):
            values.extend(raw)
        md = item.get("metadata")
        if isinstance(md, dict) and isinstance(md.get("linked_memory_ids"), list):
            values.extend(md["linked_memory_ids"])
        ids = [str(x) for x in values if x and str(x) != mid]
        if ids:
            linked[mid] = list(dict.fromkeys(ids))
    return linked


def _post_add_relations(
    result_list: List[Any],
    scope: Dict[str, Any],
    metadata: Dict[str, Any],
) -> Dict[str, Any]:
    """Refresh the read model and persist relation suggestions for new facts."""
    try:
        _invalidate_read_cache()
        all_items = _read_all_memories(force=True)
        if len(all_items) > ext_config.RELATION_MAX_ITEMS:
            # Keep add latency predictable on large corpora: explicit
            # extraction hints still create relations through lookup_memory.
            LOG.info(
                "relation proposal limited to extraction hints (%s memories > %s)",
                len(all_items),
                ext_config.RELATION_MAX_ITEMS,
            )
            all_items = []
        by_id = {str(item.get("id")): item for item in all_items if item.get("id")}
        new_items: List[Dict[str, Any]] = []
        for item in result_list:
            if not isinstance(item, dict):
                continue
            if str(item.get("event") or "").strip().upper() == "DELETE":
                continue
            mid = str(item.get("id") or "")
            if not mid:
                continue
            known = by_id.get(mid)
            if known:
                new_items.append(known)
                continue
            new_items.append(
                {
                    "id": mid,
                    "memory": item.get("memory") or item.get("data") or "",
                    "user_id": scope.get("user_id"),
                    "agent_id": scope.get("agent_id"),
                    "run_id": scope.get("run_id"),
                    "metadata": dict(metadata),
                    "created_at": item.get("created_at") or now_iso(),
                }
            )
        if not new_items:
            return {"relations_created": 0}
        linked_map = _extract_linked_map(result_list)
        created = _relations.propose_relations(new_items, all_items, linked_map=linked_map)
        return {"relations_created": len(created), "relations": created}
    except Exception as exc:  # relations must never fail an add
        LOG.warning("post-add relation processing failed: %s", str(exc)[:200])
        return {"relations_created": 0, "error": f"{type(exc).__name__}: {str(exc)[:160]}"}


# ---------------------------------------------------------------------------
# Filter Platform -> DNF untuk /search OSS
# ---------------------------------------------------------------------------

_ENTITY_KEYS = ("user_id", "agent_id", "run_id")
_OP_KEYS = {"eq", "ne", "gt", "gte", "lt", "lte", "in", "nin", "contains", "icontains"}


def _merge_condition(left: Any, right: Any) -> Any:
    if left == right:
        return left
    if isinstance(left, dict) and isinstance(right, dict):
        merged = dict(left)
        merged.update(right)
        return merged
    if isinstance(left, dict) and not isinstance(right, dict):
        if "eq" in left and str(left["eq"]) != str(right):
            return None
        merged = dict(left)
        merged.setdefault("eq", right)
        return merged
    if not isinstance(left, dict) and isinstance(right, dict):
        if "eq" in right and str(right["eq"]) != str(left):
            return None
        merged = dict(right)
        merged.setdefault("eq", left)
        return merged
    return None


def _merge_clause(left: Dict[str, Any], right: Dict[str, Any]) -> Optional[Dict[str, Any]]:
    merged = dict(left)
    for key, value in right.items():
        if key in merged:
            cond = _merge_condition(merged[key], value)
            if cond is None:
                return None
            merged[key] = cond
        else:
            merged[key] = value
    return merged


def _cross_and(left: List[Dict[str, Any]], right: List[Dict[str, Any]]) -> List[Dict[str, Any]]:
    out: List[Dict[str, Any]] = []
    for a in left:
        for b in right:
            merged = _merge_clause(a, b)
            if merged is not None:
                out.append(merged)
    return out


def _to_dnf(node: Any) -> List[Dict[str, Any]]:
    """Ubah filter bergaya Platform menjadi daftar klausa AND datar (DNF).

    Operator logika OR didistribusikan menjadi beberapa klausa; NOT tidak
    didorong ke server dan ditegakkan oleh post-filter ``_matches``.
    Field ``metadata`` yang bersarang diangkat ke level atas karena payload
    pgvector menyimpan metadata secara datar.
    """
    if not isinstance(node, dict) or not node:
        return [{}]
    clauses: List[Dict[str, Any]] = [{}]
    for key, value in node.items():
        if key == "AND" and isinstance(value, list):
            for item in value:
                clauses = _cross_and(clauses, _to_dnf(item))
        elif key == "OR" and isinstance(value, list):
            sub: List[Dict[str, Any]] = []
            for item in value:
                sub.extend(_to_dnf(item))
            clauses = _cross_and(clauses, sub)
        elif key == "NOT":
            # Ditegakkan oleh post-filter berbasis filter asli.
            continue
        elif key == "metadata" and isinstance(value, dict):
            clauses = _cross_and(clauses, _to_dnf(value))
        else:
            next_clauses: List[Dict[str, Any]] = []
            for clause in clauses:
                merged = _merge_clause(clause, {key: value})
                if merged is not None:
                    next_clauses.append(merged)
            clauses = next_clauses
        if not clauses:
            break
    return clauses


def _clause_has_entity(clause: Dict[str, Any]) -> bool:
    for key in _ENTITY_KEYS:
        value = clause.get(key)
        if isinstance(value, str) and value.strip():
            return True
    return False


def _expand_clause_scope(clause: Dict[str, Any], all_items: List[Dict[str, Any]]) -> List[Dict[str, Any]]:
    """Pastikan setiap klausa punya minimal satu entity key (syarat Memory.search OSS)."""
    if _clause_has_entity(clause):
        return [clause]
    users: set[str] = set()
    agents: set[str] = set()
    runs: set[str] = set()
    for item in all_items:
        if item.get("user_id"):
            users.add(str(item["user_id"]))
        elif item.get("agent_id"):
            agents.add(str(item["agent_id"]))
        elif item.get("run_id"):
            runs.add(str(item["run_id"]))
    expanded = [{**clause, "user_id": u} for u in sorted(users)]
    expanded += [{**clause, "agent_id": a} for a in sorted(agents)]
    expanded += [{**clause, "run_id": r} for r in sorted(runs)]
    return expanded


def _clause_subsumes(general: Dict[str, Any], specific: Dict[str, Any]) -> bool:
    """Return True when every equality constraint in ``general`` is also in ``specific``."""
    for key, val in general.items():
        if key not in specific:
            return False
        sval = specific[key]
        if isinstance(val, dict) and isinstance(sval, dict):
            if not _clause_subsumes(val, sval):
                return False
        elif sval != val:
            return False
    return True


def _prune_subsumed_clauses(clauses: List[Dict[str, Any]]) -> List[Dict[str, Any]]:
    """Drop redundant DNF clauses strictly covered by a broader clause."""
    if len(clauses) <= 1:
        return clauses
    kept: List[Dict[str, Any]] = []
    for i, cand in enumerate(clauses):
        if any(
            j != i
            and _clause_subsumes(other, cand)
            and (len(other) < len(cand) or j < i)
            for j, other in enumerate(clauses)
        ):
            continue
        kept.append(cand)
    return kept or clauses


def _search_once(clause: Dict[str, Any], query: str, top_k: int, threshold: Any, explain: bool, show_expired: bool) -> List[Dict[str, Any]]:
    payload: Dict[str, Any] = {"query": query, "filters": clause, "top_k": top_k}
    if threshold is not None:
        payload["threshold"] = threshold
    if explain:
        payload["explain"] = True
    if show_expired:
        payload["show_expired"] = True
    try:
        res = _upstream("POST", "/search", json_body=payload)
    except HTTPException as exc:
        if exc.status_code in (502, 503, 504):
            raise HTTPException(
                status_code=503,
                detail=f"search_unavailable: {_sanitize_detail(exc.detail)}",
                headers={"Retry-After": "5"},
            )
        raise
    if isinstance(res, dict):
        results = res.get("results")
        if isinstance(results, list):
            return results
    if isinstance(res, list):
        return res
    return []


def _parse_age_days(value: Any) -> Optional[float]:
    raw = str(value or "").strip()
    if not raw:
        return None
    if raw.endswith("Z"):
        raw = raw[:-1] + "+00:00"
    try:
        dt = datetime.fromisoformat(raw)
    except ValueError:
        try:
            dt = datetime.fromisoformat(raw[:10])
        except ValueError:
            return None
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=timezone.utc)
    return max(0.0, (datetime.now(timezone.utc) - dt.astimezone(timezone.utc)).total_seconds() / 86400.0)


def _compact_metadata(md: Any) -> Dict[str, Any]:
    if not isinstance(md, dict):
        return {}
    keep = {
        "kind",
        "type",
        "app_id",
        "source",
        "created_at",
        "updated_at",
        "session_id",
        "category",
        "categories",
        "profile_section",
        "review_status",
        "capture_mode",
        "attributed_to",
    }
    return {k: v for k, v in md.items() if k in keep and v is not None}


def _related_memories(
    results: List[Dict[str, Any]],
    principal: Dict[str, Any],
    *,
    include_related: bool,
) -> None:
    if not include_related or not results:
        return
    all_map = {str(item.get("id")): item for item in _read_all_memories() if item.get("id")}
    for item in results:
        mid = str(item.get("id") or "")
        if not mid:
            continue
        related: List[Dict[str, Any]] = []
        for rel in _relations.relations_for(mid):
            other_id = str(rel.get("memory_id") or "")
            other = all_map.get(other_id)
            if not other:
                continue
            try:
                _assert_memory_access(principal, other)
            except HTTPException:
                continue
            related.append(
                {
                    "id": other_id,
                    "relation": rel.get("relation"),
                    "status": rel.get("status"),
                    "direction": rel.get("direction"),
                    "confidence": rel.get("confidence"),
                    "memory": str(other.get("memory") or "")[:240],
                }
            )
        if related:
            item["related"] = related


def _apply_search_postprocessing(
    results: List[Dict[str, Any]],
    *,
    top_k: int,
    principal: Dict[str, Any],
    body: Dict[str, Any],
    include: Dict[str, Any],
) -> Dict[str, Any]:
    hidden = set() if bool(include.get("forgotten")) else _relations.hidden_memory_ids()
    filtered: List[Dict[str, Any]] = []
    for item in results:
        if not isinstance(item, dict):
            continue
        mid = str(item.get("id") or "")
        if not mid or mid in hidden:
            continue
        try:
            _assert_memory_access(principal, item)
        except HTTPException:
            continue
        filtered.append(item)

    dedupe = body.get("dedupe", True)
    dedupe = bool(dedupe) if isinstance(dedupe, bool) else True
    diversity = body.get("diversity", ext_config.DIVERSITY_ENABLED)
    diversity = bool(diversity) if isinstance(diversity, bool) else ext_config.DIVERSITY_ENABLED
    recency_boost = body.get("recency_boost", ext_config.RECENCY_BOOST)
    recency_boost = bool(recency_boost) if isinstance(recency_boost, bool) else ext_config.RECENCY_BOOST
    try:
        dedupe_threshold = float(body.get("dedupe_threshold") or ext_config.RERANK_DEDUPE_THRESHOLD)
    except (TypeError, ValueError):
        dedupe_threshold = ext_config.RERANK_DEDUPE_THRESHOLD
    dedupe_threshold = min(1.0, max(0.5, dedupe_threshold))
    explain = bool(body.get("explain"))
    max_chars = body.get("max_chars")
    try:
        max_chars = int(max_chars) if max_chars is not None else 0
    except (TypeError, ValueError):
        max_chars = 0
    max_chars = max(0, min(20_000, max_chars))
    compact = bool(body.get("compact"))
    max_total = body.get("max_total_chars")
    try:
        max_total = int(max_total) if max_total is not None else 0
    except (TypeError, ValueError):
        max_total = 0

    dynamic_kinds = {"session_summary", "error_resolution", "implementation", "verification"}
    for item in filtered:
        md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
        kind = str(md.get("kind") or md.get("type") or "record")
        score = _as_number(item.get("score")) or 0.0
        if recency_boost and kind in dynamic_kinds:
            age = _parse_age_days(item.get("updated_at") or item.get("created_at"))
            if age is not None:
                mult = 1.0 + 0.06 * math.exp(-age / 14.0)
                item["score"] = round(score * mult, 6)
                if item.get("_rrf_score") is not None:
                    item["_rrf_score"] = round(float(item["_rrf_score"]) * mult, 6)
                if explain:
                    details = item.get("score_details") if isinstance(item.get("score_details"), dict) else {}
                    details = dict(details)
                    details["gateway"] = {
                        "original_score": round(score, 6),
                        "recency_multiplier": round(mult, 6),
                    }
                    item["score_details"] = details
    if any(m.get("_rrf_score") is not None for m in filtered):
        filtered.sort(
            key=lambda m: (float(m.get("_rrf_score") or 0.0), _as_number(m.get("score")) or 0.0),
            reverse=True,
        )
    else:
        filtered.sort(key=lambda m: (_as_number(m.get("score")) or 0.0), reverse=True)

    duplicates_removed = 0
    if dedupe:
        kept: List[Dict[str, Any]] = []
        for item in filtered:
            text = str(item.get("memory") or "")
            if any(
                shingle_jaccard(text, str(existing.get("memory") or "")) >= dedupe_threshold
                for existing in kept
            ):
                duplicates_removed += 1
                continue
            kept.append(item)
        filtered = kept

    if diversity and len(filtered) > 1:
        per_kind = max(2, math.ceil(max(1, top_k) / 3))
        counts: Counter = Counter()
        primary: List[Dict[str, Any]] = []
        overflow: List[Dict[str, Any]] = []
        for item in filtered:
            md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
            kind = str(md.get("kind") or md.get("type") or "record")
            if counts[kind] < per_kind:
                primary.append(item)
                counts[kind] += 1
            else:
                overflow.append(item)
        filtered = primary + overflow

    filtered = filtered[: max(1, top_k)]
    context_chars = 0
    output: List[Dict[str, Any]] = []
    for item in filtered:
        item = dict(item)
        memory = str(item.get("memory") or "")
        if max_chars and len(memory) > max_chars:
            item["memory"] = memory[: max(0, max_chars - 1)].rstrip() + "…"
            item["truncated"] = True
        if compact:
            item["metadata"] = _compact_metadata(item.get("metadata"))
        size = len(str(item.get("memory") or "")) + len(
            json.dumps(item.get("metadata") or {}, ensure_ascii=False, default=str)
        )
        if max_total and output and context_chars + size > max_total:
            break
        context_chars += size
        output.append(item)
    _related_memories(output, principal, include_related=bool(include.get("related")))
    return {
        "results": output,
        "duplicates_removed": duplicates_removed,
        "context_chars": context_chars,
    }


def _search_memories_core(
    body: Dict[str, Any],
    principal: Dict[str, Any],
    *,
    top_k: int,
    threshold: Any,
    explain: bool,
    show_expired: bool,
    include: Dict[str, Any],
) -> Dict[str, Any]:
    query = str(body.get("query") or "").strip()
    if not query:
        return {"results": [], "duplicates_removed": 0, "context_chars": 0}
    raw_filters = body.get("filters")
    filters: Dict[str, Any] = raw_filters if isinstance(raw_filters, dict) else {}
    scope_clauses: List[Dict[str, Any]] = []
    for key in ("user_id", "agent_id", "run_id", "app_id"):
        value = body.get(key)
        if isinstance(value, str) and value.strip():
            if key in ("user_id", "app_id"):
                _assert_principal_scope(principal, **{key: value.strip()})
            scope_clauses.append({key: value.strip()})
    for key, value in _principal_constraints(principal).items():
        scope_clauses.append({key: value})
    if scope_clauses:
        combined = [filters] + scope_clauses if filters else scope_clauses
        raw_combined: Dict[str, Any] = combined[0] if len(combined) == 1 else {"AND": combined}
    else:
        raw_combined = filters
    original_filters = _canonicalize_filters(
        raw_combined,
        preserve_app_id=_alias_app(str(principal["app_id"])) if principal.get("app_id") else None,
    )

    dnf = _to_dnf(original_filters)
    if not dnf:
        return {"results": [], "duplicates_removed": 0, "context_chars": 0}
    clauses: List[Dict[str, Any]] = []
    all_items_cache: Optional[List[Dict[str, Any]]] = None
    for clause in dnf:
        if _clause_has_entity(clause):
            clauses.append(clause)
        else:
            if all_items_cache is None:
                all_items_cache = _read_all_memories()
            clauses.extend(_expand_clause_scope(clause, all_items_cache))

    unique: List[Dict[str, Any]] = []
    seen: set[str] = set()
    for clause in clauses:
        sig = json.dumps(clause, sort_keys=True, ensure_ascii=False, default=str)
        if sig not in seen:
            seen.add(sig)
            unique.append(clause)
    unique = _prune_subsumed_clauses(unique)
    if not unique:
        # Without an explicit entity filter the read model supplies the scope.
        # If that read failed we must not pretend the search succeeded.
        if _read_cache_error and _read_cache_source != "postgres":
            raise HTTPException(
                status_code=503,
                detail=f"search_unavailable: {_read_cache_error}",
                headers={"Retry-After": "5"},
            )
        return {"results": [], "duplicates_removed": 0, "context_chars": 0}

    overfetch = min(100, max(top_k, top_k * 2 + 5))
    merged: Dict[str, Dict[str, Any]] = {}
    order: List[str] = []
    errors: List[HTTPException] = []

    def run(clause: Dict[str, Any]) -> List[Dict[str, Any]]:
        return _search_once(clause, query, overfetch, threshold, explain, show_expired)

    if len(unique) == 1:
        batches = [run(unique[0])]
    else:
        batches = []
        with concurrent.futures.ThreadPoolExecutor(max_workers=min(4, len(unique))) as pool:
            futures = [pool.submit(run, clause) for clause in unique]
            for fut in futures:
                try:
                    batches.append(fut.result())
                except HTTPException as exc:
                    errors.append(exc)
    if errors and not batches:
        raise errors[0]
    for batch in batches:
        for item in batch:
            if not isinstance(item, dict):
                continue
            norm = _normalize_memory(item)
            mid = str(norm.get("id") or "")
            if not mid:
                continue
            score = _as_number(norm.get("score")) or 0.0
            if mid in merged:
                old_score = _as_number(merged[mid].get("score")) or 0.0
                if score > old_score:
                    merged[mid] = norm
            else:
                merged[mid] = norm
                order.append(mid)

    results = [merged[mid] for mid in order]
    if original_filters:
        results = [m for m in results if _matches(_flatten_memory(m), original_filters)]

    # Optional bi-temporal point-in-time query (Graphiti-style).
    as_of_raw = body.get("as_of")
    as_of_dt = None
    if as_of_raw:
        raw_s = str(as_of_raw).strip()
        if raw_s.endswith("Z"):
            raw_s = raw_s[:-1] + "+00:00"
        try:
            as_of_dt = datetime.fromisoformat(raw_s)
            if as_of_dt.tzinfo is None:
                as_of_dt = as_of_dt.replace(tzinfo=timezone.utc)
        except ValueError:
            raise HTTPException(status_code=400, detail="as_of must be an ISO-8601 timestamp or date")
    vmap = _relations.validity_map() if (as_of_dt is not None or explain or include.get("temporal")) else {}

    # Hybrid BM25/exact-token RRF fusion on public.memories (Hindsight-style, 0 LLM calls).
    use_hybrid = body.get("hybrid_lexical", ext_config.HYBRID_MEMORY_SEARCH)
    use_hybrid = bool(use_hybrid) if isinstance(use_hybrid, bool) else ext_config.HYBRID_MEMORY_SEARCH
    lexical_added = 0
    scoped_corpus: Optional[List[Dict[str, Any]]] = None
    if use_hybrid or (as_of_dt is None and ext_config.VERSION_FRESHNESS):
        if all_items_cache is None:
            all_items_cache = _read_all_memories()
        scoped_corpus = (
            [m for m in all_items_cache if _matches(_flatten_memory(m), original_filters)]
            if original_filters
            else list(all_items_cache)
        )
        if as_of_dt is not None:
            scoped_corpus = [m for m in scoped_corpus if is_valid_at(m, as_of_dt, vmap)]
    if use_hybrid and scoped_corpus is not None:
        results, lexical_added = lexical_hybrid_fuse(
            results,
            scoped_corpus,
            query,
            overfetch=overfetch,
            lexical_weight=ext_config.HYBRID_LEXICAL_WEIGHT,
        )
    else:
        results.sort(key=lambda m: (_as_number(m.get("score")) or 0.0), reverse=True)

    stale_demoted = 0
    if as_of_dt is None and ext_config.VERSION_FRESHNESS and scoped_corpus is not None:
        results, stale_demoted = apply_version_freshness(results, query, scoped_corpus)

    if as_of_dt is not None:
        results = [m for m in results if is_valid_at(m, as_of_dt, vmap)]
        include = {**include, "forgotten": True}

    processed = _apply_search_postprocessing(
        results,
        top_k=top_k,
        principal=principal,
        body=body,
        include=include,
    )
    # Strip internal RRF/freshness helper fields unless explain=True; attach temporal only when requested.
    for item in processed.get("results") or []:
        rrf_val = item.pop("_rrf_score", None)
        lex_hits = item.pop("_lex_hits", None)
        fresh_val = item.pop("_version_freshness", None)
        if explain and (rrf_val is not None or lex_hits is not None):
            details = dict(item.get("score_details") or {}) if isinstance(item.get("score_details"), dict) else {}
            details["hybrid"] = {"rrf_score": rrf_val, "lexical_hits": lex_hits or 0}
            item["score_details"] = details
        if explain and fresh_val is not None:
            details = dict(item.get("score_details") or {}) if isinstance(item.get("score_details"), dict) else {}
            details["version_freshness"] = fresh_val
            item["score_details"] = details
        if explain or include.get("temporal"):
            mid = str(item.get("id") or "")
            vrow = vmap.get(mid) or {}
            item["temporal"] = {
                "valid_from": vrow.get("valid_from") or item.get("created_at"),
                "valid_until": vrow.get("valid_until"),
                "superseded_by": vrow.get("superseded_by"),
                "is_current": not bool(vrow.get("valid_until")),
            }
    if explain:
        processed["lexical_added"] = lexical_added
        processed["stale_demoted"] = stale_demoted
        processed["hybrid_memory_search"] = use_hybrid
        processed["kind_normalization"] = ext_config.NORMALIZE_MEMORY_KIND
        processed["strict_workspace_scope"] = not ext_config.EXPAND_WORKSPACE_APP
    if errors:
        processed["warnings"] = [
            f"{len(errors)} search clause(s) failed upstream and were skipped"
        ]
    return processed


def _extract_scope_from_body(body: Dict[str, Any], principal: Dict[str, Any]) -> Dict[str, Optional[str]]:
    user_id = body.get("user_id") if isinstance(body.get("user_id"), str) else None
    app_id = body.get("app_id") if isinstance(body.get("app_id"), str) else None
    if user_id:
        _assert_principal_scope(principal, user_id=user_id)
    if app_id:
        _assert_principal_scope(principal, app_id=app_id)
    constraints = _principal_constraints(principal)
    return {
        "user_id": (str(user_id).strip() if user_id else None) or constraints.get("user_id"),
        "app_id": (str(app_id).strip() if app_id else None) or constraints.get("app_id"),
    }


def _platform_search(
    body: Dict[str, Any],
    *,
    request: Optional[Request] = None,
    principal: Optional[Dict[str, Any]] = None,
) -> Dict[str, Any]:
    started = time.perf_counter()
    principal = principal or (_principal(request) if request is not None else master_principal())
    _enforce_scope(principal, "read")
    query = str(body.get("query") or "").strip()
    if not query:
        return {"results": [], "count": 0, "search_time_ms": 0.0, "search_mode": "memories"}
    top_k = _clamp_limit(body.get("top_k") or body.get("limit") or 10, default=10, maximum=100)
    threshold = body.get("threshold")
    if threshold is not None:
        try:
            threshold = float(threshold)
        except (TypeError, ValueError):
            raise HTTPException(status_code=400, detail="threshold harus berupa angka.")
        if threshold < 0 or threshold > 1:
            raise HTTPException(status_code=400, detail="threshold harus di antara 0 dan 1.")
    explain = bool(body.get("explain"))
    show_expired = bool(body.get("show_expired"))
    include = body.get("include") if isinstance(body.get("include"), dict) else {}
    if bool(body.get("show_forgotten")):
        include = {**include, "forgotten": True}
    mode = str(body.get("search_mode") or body.get("searchMode") or "memories").strip().lower()
    if mode in ("memory", "memories"):
        mode = "memories"
    elif mode in ("chunk", "chunks", "documents"):
        mode = "chunks"
    elif mode in ("hybrid", "all"):
        mode = "hybrid"
    else:
        raise HTTPException(status_code=400, detail="search_mode must be memories, chunks, or hybrid")

    if mode == "memories":
        result = _search_memories_core(
            body,
            principal,
            top_k=top_k,
            threshold=threshold,
            explain=explain,
            show_expired=show_expired,
            include=include,
        )
        elapsed = round((time.perf_counter() - started) * 1000.0, 1)
        return {
            **result,
            "count": len(result["results"]),
            "search_mode": "memories",
            "search_time_ms": elapsed,
        }

    scope = _extract_scope_from_body(body, principal)
    doc_ids = body.get("doc_ids") or body.get("document_ids")
    if isinstance(doc_ids, str):
        doc_ids = [doc_ids]
    if not isinstance(doc_ids, list):
        doc_ids = None
    chunk_threshold = body.get("chunk_threshold")
    if chunk_threshold is not None:
        try:
            chunk_threshold = float(chunk_threshold)
        except (TypeError, ValueError):
            raise HTTPException(status_code=400, detail="chunk_threshold harus berupa angka.")
        chunk_threshold = max(0.0, min(1.0, chunk_threshold))
    elif mode == "chunks":
        chunk_threshold = threshold
    chunks = _documents.search_chunks(
        query,
        user_id=scope.get("user_id"),
        app_id=scope.get("app_id"),
        doc_ids=doc_ids,
        top_k=max(top_k, min(20, top_k * 2)) if mode == "hybrid" else top_k,
        threshold=chunk_threshold,
    )
    chunk_results = chunks.get("results") or []
    warning = chunks.get("warning")
    max_chars = body.get("max_chars")
    try:
        max_chars_val = int(max_chars) if max_chars is not None else 0
    except (TypeError, ValueError):
        max_chars_val = 0
    if max_chars_val > 0:
        for item in chunk_results:
            content = str(item.get("chunk") or "")
            if len(content) > max_chars_val:
                item["chunk"] = content[: max(0, max_chars_val - 1)].rstrip() + "…"
                item["content"] = item["chunk"]
                item["truncated"] = True
    if mode == "chunks":
        elapsed = round((time.perf_counter() - started) * 1000.0, 1)
        out = {
            "results": chunk_results[:top_k],
            "count": len(chunk_results[:top_k]),
            "search_mode": "chunks",
            "search_time_ms": elapsed,
            "documents_matched": len(chunk_results),
        }
        if warning:
            out["warning"] = warning
        return out

    memory_limit = max(top_k, min(20, top_k * 2))
    memories = _search_memories_core(
        body,
        principal,
        top_k=memory_limit,
        threshold=threshold,
        explain=explain,
        show_expired=show_expired,
        include=include,
    )
    memory_results = memories.get("results") or []
    combined: Dict[str, Dict[str, Any]] = {}
    for rank, item in enumerate(memory_results):
        mid = str(item.get("id") or "")
        if not mid:
            continue
        item = dict(item)
        item.setdefault("type", "memory")
        item["rrf_score"] = 1.0 / (60.0 + rank + 1)
        combined[mid] = item
    for rank, item in enumerate(chunk_results):
        cid = str(item.get("id") or "")
        if not cid:
            continue
        item = dict(item)
        item["rrf_score"] = 1.0 / (60.0 + rank + 1)
        combined[cid] = item
    merged = sorted(combined.values(), key=lambda it: float(it.get("rrf_score") or 0.0), reverse=True)
    elapsed = round((time.perf_counter() - started) * 1000.0, 1)
    out = {
        "results": merged[:top_k],
        "count": len(merged[:top_k]),
        "search_mode": "hybrid",
        "search_time_ms": elapsed,
        "memory_count": len(memory_results),
        "chunk_count": len(chunk_results),
        "duplicates_removed": memories.get("duplicates_removed", 0),
        "context_chars": memories.get("context_chars", 0),
    }
    if warning:
        out["warning"] = warning
    return out


# ---------------------------------------------------------------------------
# Route gateway
# ---------------------------------------------------------------------------

@app.get("/health")
def health():
    upstream_ok = False
    try:
        resp = _client.get("/auth/setup-status", timeout=4.0)
        upstream_ok = resp.status_code == 200
    except Exception:
        upstream_ok = False
    try:
        doc_stats = _documents.stats()
    except Exception:
        doc_stats = {"documents": 0, "chunks": 0}
    rm = _read_model_health()
    rm_public = {
        "enabled": bool(rm.get("enabled")),
        "source": rm.get("source"),
        "cached_items": rm.get("cached_items"),
        "cache_ttl_seconds": rm.get("cache_ttl_seconds"),
        "has_error": bool(rm.get("error")),
    }
    return {
        "status": "ok" if upstream_ok else "degraded",
        "backend": "mem0-oss-official",
        "version": "2.2.1",
        "extensions_version": EXTENSIONS_VERSION,
        "upstream": upstream_ok,
        "features": FEATURES,
        "read_model": rm_public,
        "storage": {
            "extension_backend": _ext_store.dialect,
            "database": _ext_store.is_postgres,
            "has_error": bool(_ext_store.db_error),
        },
        "embedder": _embedder.health(),
        "documents": doc_stats,
        "dreaming": _dreaming.status() if _dreaming is not None else {
            "enabled": ext_config.DREAMING_ENABLED,
            "running": False,
        },
    }


@app.get("/v1/ping/", dependencies=[Depends(verify_auth)])
@app.get("/v1/ping", dependencies=[Depends(verify_auth)])
def ping(request: Request):
    _enforce_scope(_principal(request), "read")
    summary = _upstream_config_summary()
    return {
        "status": "ok",
        "backend": "mem0-oss-official",
        "version": "2.2.1",
        "keys": 1,
        "models": [summary["llm_model"]] if summary.get("llm_model") else [],
        "embedder": summary.get("embedder_model"),
        "embedding_dims": summary.get("embedding_dims"),
    }


@app.get("/v1/event/{event_id}/", dependencies=[Depends(verify_auth)])
@app.get("/v1/event/{event_id}", dependencies=[Depends(verify_auth)])
def event_status(event_id: str, request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    with _events_lock:
        event = _events.get(event_id)
        if event is None:
            raise HTTPException(status_code=404, detail="Event not found or expired")
        owner = event.get("owner_id")
        if not principal.get("master") and owner and owner != principal.get("id"):
            raise HTTPException(status_code=403, detail="Event belongs to another key")
        return {k: v for k, v in event.items() if k != "owner_id"}


@app.get("/v1/stats/", dependencies=[Depends(verify_auth)])
@app.get("/v1/stats", dependencies=[Depends(verify_auth)])
def stats(request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    items = _filter_principal_items(_read_all_memories(), principal)
    ordered = _sort_by_time_desc(items)
    latest = None
    if ordered:
        latest = ordered[0].get("updated_at") or ordered[0].get("created_at")
    summary = _upstream_config_summary()
    hidden = _relations.hidden_memory_ids()
    item_ids = {str(it.get("id")) for it in items if it.get("id")}
    is_global = bool(principal.get("master") or (has_scope(principal, "admin") and not principal.get("user_id") and not principal.get("app_id")))
    superseded_count = len(hidden) if is_global else len(hidden & item_ids)
    try:
        doc_stats = _documents.stats(
            user_id=principal.get("user_id"), app_id=principal.get("app_id")
        )
    except Exception:
        doc_stats = {"documents": 0, "chunks": 0}
    if is_global:
        relation_total = (_ext_store.query_one("SELECT COUNT(*) AS n FROM {p}relations") or {}).get("n") or 0
        review_pending = (_ext_store.query_one("SELECT COUNT(*) AS n FROM {p}review_queue WHERE status = 'pending'") or {}).get("n") or 0
    else:
        relation_total = None
        review_pending = None
    return {
        "total": len(items),
        "sampled": len(items),
        "users": _facets(items, "user_id"),
        "apps": _facets(items, "app_id"),
        "agents": _facets(items, "agent_id"),
        "runs": _facets(items, "run_id"),
        "latest_at": latest,
        "models": [summary["llm_model"]] if summary.get("llm_model") else [],
        "keys": 1,
        "backend": "mem0-oss-official",
        "version": "2.2.1",
        "extensions_version": EXTENSIONS_VERSION,
        "collection": summary.get("collection") or "memories",
        "embedder": summary.get("embedder_model") or "Qwen3-Embedding-0.6B",
        "embedding_dims": summary.get("embedding_dims") or ext_config.EMBED_DIMS,
        "read_model": _read_model_health(),
        "storage": {
            "extension_backend": _ext_store.dialect,
            "database": _ext_store.is_postgres,
        },
        "documents": doc_stats.get("documents", 0),
        "chunks": doc_stats.get("chunks", 0),
        "relations": int(relation_total) if relation_total is not None else None,
        "review_pending": int(review_pending) if review_pending is not None else None,
        "superseded": superseded_count,
        "features": FEATURES,
    }


@app.get("/v1/history/", dependencies=[Depends(verify_auth)])
@app.get("/v1/history", dependencies=[Depends(verify_auth)])
def history(request: Request, limit: int = Query(20, ge=1, le=100)):
    _require_global_admin(_principal(request))
    results = _recent_history(limit)
    return {"count": len(results), "results": results}


@app.get("/v1/requests/", dependencies=[Depends(verify_auth)])
@app.get("/v1/requests", dependencies=[Depends(verify_auth)])
def request_logs(request: Request, limit: int = Query(50, ge=1, le=200)):
    """Recent API request logs (global admin/master only)."""
    _require_global_admin(_principal(request))
    res = _upstream("GET", "/requests", params={"limit": limit})
    items = res if isinstance(res, list) else (
        res.get("results", []) if isinstance(res, dict) else []
    )
    results = [item for item in items if isinstance(item, dict)] if isinstance(items, list) else []
    return {
        "count": len(results),
        "total": len(results),
        "limit": limit,
        "results": results,
    }


@app.post("/v3/memories/add/", dependencies=[Depends(verify_auth)])
@app.post("/v3/memories/add", dependencies=[Depends(verify_auth)])
@app.post("/v1/memories/", dependencies=[Depends(verify_auth)])
@app.post("/v1/memories", dependencies=[Depends(verify_auth)])
def add_memories(body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "write")
    messages = body.get("messages")
    if messages is None and isinstance(body.get("text"), str):
        messages = body["text"]
    if isinstance(messages, str):
        messages = [{"role": "user", "content": messages}]
    if isinstance(messages, dict):
        messages = [messages]
    if not isinstance(messages, list) or not messages:
        raise HTTPException(status_code=400, detail="messages is required")
    clean_messages: List[Dict[str, str]] = []
    for msg in messages:
        if not isinstance(msg, dict):
            continue
        role = str(msg.get("role") or "user")
        content = msg.get("content")
        if not isinstance(content, str) or not content.strip():
            continue
        item = {"role": role, "content": content}
        if isinstance(msg.get("name"), str) and msg["name"].strip():
            item["name"] = msg["name"].strip()
        clean_messages.append(item)
    if not clean_messages:
        raise HTTPException(status_code=400, detail="messages is required")

    raw_scope = _extract_scope(body)
    if not raw_scope and principal.get("user_id"):
        raw_scope = {"user_id": str(principal["user_id"])}
    if not raw_scope:
        raise HTTPException(status_code=400, detail="One of user_id, agent_id, run_id is required")

    metadata: Dict[str, Any] = {}
    if isinstance(body.get("metadata"), dict):
        metadata.update(body["metadata"])
    for key in ("app_id", "source"):
        value = body.get(key)
        if isinstance(value, str) and value.strip():
            # Top-level scope fields win over nested metadata to match list/search.
            metadata[key] = value.strip()
    _ensure_metadata_kind(clean_messages, metadata)
    infer = body.get("infer", True) if isinstance(body.get("infer", True), bool) else True
    if not infer and ext_config.NORMALIZE_MEMORY_KIND:
        raw_text = "\n".join(m["content"] for m in clean_messages)
        metadata["kind"] = normalize_memory_kind(raw_text, str(metadata.get("kind") or ""))

    # Normalisasi scope: user -> nama orang, app -> nama proyek, agent -> harness,
    # run -> label pekerjaan. ID sesi asli tetap disimpan di metadata.session_id.
    raw_app = metadata.get("app_id")
    app_id = _alias_app(raw_app) if isinstance(raw_app, str) and raw_app.strip() else (
        str(principal["app_id"]) if principal.get("app_id") else WORKSPACE_APP_ID
    )
    harness = _harness_from_request(request, metadata, body)

    existing_session = metadata.get("session_id") if isinstance(metadata.get("session_id"), str) else ""
    raw_run = raw_scope.get("run_id")
    run_value = raw_run.strip() if isinstance(raw_run, str) and raw_run.strip() else ""
    if run_value and _is_session_id(run_value):
        run_id = app_id
        session_id = run_value
    elif run_value:
        run_id = run_value
        session_id = existing_session
    else:
        run_id = app_id
        session_id = existing_session

    scope: Dict[str, str] = {}
    raw_user = raw_scope.get("user_id")
    if raw_user:
        scope["user_id"] = str(_alias_user(raw_user))
    elif principal.get("user_id"):
        scope["user_id"] = str(principal["user_id"])
    scope["agent_id"] = _canonical_agent_id(raw_scope.get("agent_id"), harness)
    scope["run_id"] = run_id
    _assert_principal_scope(
        principal,
        user_id=scope.get("user_id"),
        app_id=app_id,
    )

    for key in ("user_id", "agent_id", "run_id", "app_id", "session_id"):
        metadata.pop(key, None)
    metadata["app_id"] = app_id
    if session_id and session_id.strip():
        metadata["session_id"] = session_id.strip()

    parts: List[str] = []
    for key in ("agent_custom_instructions", "custom_instructions"):
        value = body.get(key)
        if isinstance(value, str) and value.strip():
            parts.append(value.strip())
    prompt = "\n\n".join(parts) if parts else body.get("prompt")
    if not isinstance(prompt, str) or not prompt.strip():
        prompt = None
    prompt = _context.build_prompt(prompt, scope.get("user_id"), app_id)

    payload: Dict[str, Any] = {"messages": clean_messages}
    payload.update(scope)
    payload["metadata"] = metadata
    payload["infer"] = infer
    if prompt:
        payload["prompt"] = prompt
    for key in ("expiration_date", "memory_type"):
        value = body.get(key)
        if value is not None:
            payload[key] = value

    summary = _upstream_config_summary()
    model_used = summary.get("llm_model")
    event_id = f"sync-{uuid.uuid4()}"

    if infer:
        # Platform /v3 add bersifat asinkron: kembalikan event_id segera, ekstraksi
        # LLM dijalankan di background agar klien (timeout 15 dtk) tidak timeout.
        _set_event(
            event_id,
            {"id": event_id, "status": "PENDING", "results": []},
        )

        def _worker() -> None:
            try:
                with _ADD_SEMAPHORE:
                    res = _upstream("POST", "/memories", json_body=payload)
                results = (
                    res.get("results", [])
                    if isinstance(res, dict)
                    else (res if isinstance(res, list) else [])
                )
                result_list = results if isinstance(results, list) else []
                event_payload: Dict[str, Any] = {
                    "id": event_id,
                    "owner_id": str(principal.get("id") or "master"),
                    "status": "SUCCEEDED",
                    "results": result_list,
                }
                if model_used:
                    event_payload["model_used"] = model_used
                _set_event(event_id, event_payload)
                _post_add_relations(result_list, scope, metadata)
            except HTTPException as exc:
                _set_event(
                    event_id,
                    {
                        "id": event_id,
                        "owner_id": str(principal.get("id") or "master"),
                        "status": "FAILED",
                        "results": [],
                        "error": _sanitize_detail(exc.detail),
                    },
                )
            except Exception as exc:  # pragma: no cover - pengaman thread
                _set_event(
                    event_id,
                    {
                        "id": event_id,
                        "owner_id": str(principal.get("id") or "master"),
                        "status": "FAILED",
                        "results": [],
                        "error": f"{type(exc).__name__}: {exc}"[:300],
                    },
                )

        _ADD_EXECUTOR.submit(_worker)
        out: Dict[str, Any] = {"event_id": event_id, "status": "PENDING", "results": []}
        if model_used:
            out["model_used"] = model_used
        return out

    res = _upstream("POST", "/memories", json_body=payload)
    results = res.get("results", []) if isinstance(res, dict) else (res if isinstance(res, list) else [])
    result_list = results if isinstance(results, list) else []
    _remember_event(event_id, result_list)
    _post_add_relations(result_list, scope, metadata)
    out = {
        "event_id": event_id,
        "status": "SUCCEEDED",
        "results": result_list,
    }
    if model_used:
        out["model_used"] = model_used
    return out


@app.post("/v3/memories/search/", dependencies=[Depends(verify_auth)])
@app.post("/v3/memories/search", dependencies=[Depends(verify_auth)])
@app.post("/v2/memories/search/", dependencies=[Depends(verify_auth)])
@app.post("/v2/memories/search", dependencies=[Depends(verify_auth)])
@app.post("/v1/memories/search/", dependencies=[Depends(verify_auth)])
@app.post("/v1/memories/search", dependencies=[Depends(verify_auth)])
def search_memories(body: Dict[str, Any], request: Request):
    return _platform_search(body, request=request)


@app.post("/search")
async def search_memories_compat(request: Request):
    """`/search` melayani dua audiens.

    - Klien Platform/gateway memakai API token gateway -> pencarian ternormalisasi.
    - Dashboard/admin official memakai JWT Bearer -> diteruskan ke upstream resmi
      agar endpoint REST `/search` resmi tetap berfungsi lewat gateway publik.
    """
    token = _request_api_token(request)
    principal = _keys.authenticate(token) if token else None
    if principal is None and token.startswith("m0k_"):
        raise HTTPException(status_code=401, detail="Invalid or revoked API key")
    if principal is not None:
        try:
            body = await request.json()
        except Exception:
            raise HTTPException(status_code=400, detail="Invalid JSON body")
        if not isinstance(body, dict):
            raise HTTPException(status_code=422, detail="JSON object body required")
        return _platform_search(body, principal=principal)
    return await official_passthrough("search", request)


@app.post("/v3/memories/", dependencies=[Depends(verify_auth)])
@app.post("/v3/memories", dependencies=[Depends(verify_auth)])
@app.post("/v2/memories/", dependencies=[Depends(verify_auth)])
@app.post("/v2/memories", dependencies=[Depends(verify_auth)])
@app.get("/v1/memories/", dependencies=[Depends(verify_auth)])
@app.get("/v1/memories", dependencies=[Depends(verify_auth)])
def list_memories(request: Request, body: Optional[Dict[str, Any]] = Body(default=None)):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    b = body if isinstance(body, dict) else {}
    for key in ("user_id", "app_id"):
        value = b.get(key)
        if not (isinstance(value, str) and value.strip()):
            value = request.query_params.get(key)
        if isinstance(value, str) and value.strip():
            _assert_principal_scope(principal, **{key: value.strip()})
    filters: Dict[str, Any] = b.get("filters") if isinstance(b.get("filters"), dict) else {}
    for key in ("user_id", "agent_id", "run_id", "app_id"):
        if not filters.get(key) and isinstance(b.get(key), str) and b[key].strip():
            filters = {"AND": [filters, {key: b[key].strip()}]} if filters else {key: b[key].strip()}
        value = request.query_params.get(key)
        if isinstance(value, str) and value.strip():
            filters = {"AND": [filters, {key: value.strip()}]} if filters else {key: value.strip()}
    for key, value in _principal_constraints(principal).items():
        filters = {"AND": [filters, {key: value}]} if filters else {key: value}
    if filters:
        filters = _canonicalize_filters(
            filters,
            preserve_app_id=_alias_app(str(principal["app_id"])) if principal.get("app_id") else None,
        )

    page = 1
    try:
        page = max(1, int(request.query_params.get("page") or 1))
    except (TypeError, ValueError):
        page = 1
    page_size: Optional[int] = None
    raw_page_size = request.query_params.get("page_size")
    if raw_page_size is not None:
        page_size = _clamp_limit(raw_page_size, default=100, maximum=1000)
    limit = _clamp_limit(
        request.query_params.get("limit")
        or request.query_params.get("top_k")
        or b.get("limit")
        or b.get("top_k")
        or (page_size or 200),
        default=200,
        maximum=5000,
    )

    all_items = _read_all_memories()
    if filters:
        matched = [m for m in all_items if _matches(_flatten_memory(m), filters)]
    else:
        matched = all_items
    matched = _filter_principal_items(matched, principal)
    id_prefix = str(request.query_params.get("id_prefix") or "").strip().lower()
    if id_prefix:
        matched = [m for m in matched if str(m.get("id") or "").lower().startswith(id_prefix)]
    sort_raw = str(request.query_params.get("sort") or b.get("sort") or "updated_at:desc")
    field, _, direction = sort_raw.partition(":")
    field = field.strip() or "updated_at"
    direction = direction.strip().lower() or "desc"
    if field not in ("created_at", "updated_at", "memory", "id"):
        raise HTTPException(status_code=400, detail="sort field must be created_at, updated_at, memory, or id")
    if direction not in ("asc", "desc"):
        raise HTTPException(status_code=400, detail="sort direction must be asc or desc")
    matched.sort(
        key=lambda m: str(m.get(field) or ""),
        reverse=(direction == "desc"),
    )
    total = len(matched)
    if page_size is not None:
        start = (page - 1) * page_size
        sliced = matched[start : start + page_size]
        has_next = start + page_size < total
        return {
            "count": len(sliced),
            "total": total,
            "next": page + 1 if has_next else None,
            "previous": page - 1 if page > 1 else None,
            "results": sliced,
        }
    results = matched[:limit]
    return {
        "count": len(results),
        "total": total,
        "next": None,
        "previous": None,
        "results": results,
    }


@app.get("/v1/memories/{memory_id}/", dependencies=[Depends(verify_auth)])
def get_memory(memory_id: str, request: Request):
    _enforce_scope(_principal(request), "read")
    return _accessible_memory(memory_id, _principal(request))


@app.get("/v1/memories/{memory_id}/history/", dependencies=[Depends(verify_auth)])
@app.get("/v1/memories/{memory_id}/history", dependencies=[Depends(verify_auth)])
def memory_history(memory_id: str, request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    safe_id = _validate_path_id(memory_id, "memory_id")
    _accessible_memory(safe_id, principal)
    return _upstream("GET", f"/memories/{safe_id}/history")


@app.put("/v1/memories/{memory_id}/", dependencies=[Depends(verify_auth)])
@app.put("/v1/memories/{memory_id}", dependencies=[Depends(verify_auth)])
def update_memory(memory_id: str, body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "write")
    safe_id = _validate_path_id(memory_id, "memory_id")
    _accessible_memory(safe_id, principal)
    payload: Dict[str, Any] = {}
    text = body.get("text") if body.get("text") is not None else body.get("memory")
    if text is None:
        text = body.get("data")
    if text is not None:
        if not isinstance(text, str) or not text.strip():
            raise HTTPException(status_code=400, detail="text must be non-empty")
        payload["text"] = text
    if isinstance(body.get("metadata"), dict):
        md = dict(body["metadata"])
        if isinstance(md.get("app_id"), str) and md["app_id"].strip():
            md["app_id"] = _alias_app(md["app_id"])
            _assert_principal_scope(principal, app_id=md["app_id"])
        if isinstance(md.get("user_id"), str) and md["user_id"].strip():
            md["user_id"] = str(_alias_user(md["user_id"]))
            _assert_principal_scope(principal, user_id=md["user_id"])
        payload["metadata"] = md
    if "expiration_date" in body:
        payload["expiration_date"] = body.get("expiration_date")
    if not payload:
        raise HTTPException(status_code=400, detail="At least one of text, metadata, or expiration_date is required")
    result = _upstream("PUT", f"/memories/{safe_id}", json_body=payload)
    _invalidate_read_cache()
    audit(
        _ext_store,
        principal.get("id") or "master",
        "update_memory",
        safe_id,
        {"fields": sorted(payload.keys())},
    )
    return result


@app.delete("/v1/memories/{memory_id}/", dependencies=[Depends(verify_auth)])
@app.delete("/v1/memories/{memory_id}", dependencies=[Depends(verify_auth)])
def delete_memory(memory_id: str, request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "delete")
    safe_id = _validate_path_id(memory_id, "memory_id")
    _accessible_memory(safe_id, principal)
    res = _upstream("DELETE", f"/memories/{safe_id}")
    _invalidate_read_cache()
    audit(_ext_store, principal.get("id") or "master", "delete_memory", safe_id, {})
    message = res.get("message") if isinstance(res, dict) else None
    return {"message": message or "Memory deleted successfully"}


@app.delete("/v1/memories/", dependencies=[Depends(verify_auth)])
@app.delete("/v1/memories", dependencies=[Depends(verify_auth)])
def delete_all_memories(request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "delete")
    params: Dict[str, str] = {}
    for key in ("user_id", "agent_id", "run_id"):
        value = request.query_params.get(key)
        if value and value != "*":
            value = value.strip()
            if key == "user_id":
                value = str(_alias_user(value))
            elif key == "agent_id":
                value = AGENT_ID_ALIASES.get(value, value)
            params[key] = value
    app_filter = request.query_params.get("app_id")
    app_filter = _alias_app(app_filter.strip()) if isinstance(app_filter, str) and app_filter.strip() else None
    constraints = _principal_constraints(principal)
    _assert_principal_scope(principal, user_id=params.get("user_id"), app_id=app_filter)
    if constraints.get("user_id"):
        params["user_id"] = constraints["user_id"]
    if constraints.get("app_id"):
        app_filter = constraints["app_id"]
    if not params and not app_filter:
        raise HTTPException(status_code=400, detail="One of user_id, agent_id, run_id, app_id is required")
    if not principal.get("master") and not params.get("user_id") and not app_filter:
        raise HTTPException(status_code=403, detail="Scoped keys must include user_id or app_id for bulk delete")
    if app_filter or not principal.get("master"):
        items = _filter_principal_items(_read_all_memories(), principal)
        victims: List[str] = []
        for item in items:
            md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
            if app_filter and str(md.get("app_id") or item.get("app_id") or "") != app_filter:
                continue
            if params.get("user_id") and str(item.get("user_id") or "") != params["user_id"]:
                continue
            if params.get("agent_id") and str(item.get("agent_id") or "") != params["agent_id"]:
                continue
            if params.get("run_id") and str(item.get("run_id") or "") != params["run_id"]:
                continue
            if item.get("id"):
                victims.append(str(item["id"]))
        deleted = 0
        errors: List[Dict[str, str]] = []
        for mid in victims:
            try:
                safe_id = _validate_path_id(mid, "memory_id")
                _upstream("DELETE", f"/memories/{safe_id}")
                deleted += 1
            except HTTPException as exc:
                errors.append({"id": mid, "error": _sanitize_detail(exc.detail)})
        _invalidate_read_cache()
        audit(_ext_store, principal.get("id") or "master", "bulk_delete", app_filter or "scope", {"deleted": deleted, "errors": len(errors)})
        out: Dict[str, Any] = {"message": "Memories deleted successfully", "deleted": deleted}
        if errors:
            out["errors"] = errors
        return out
    _upstream("DELETE", "/memories", params=params)
    _invalidate_read_cache()
    audit(_ext_store, principal.get("id") or "master", "bulk_delete", json.dumps(params, ensure_ascii=False), {})
    return {"message": "Memories deleted successfully"}


@app.get("/v1/entities/", dependencies=[Depends(verify_auth)])
@app.get("/v2/entities/", dependencies=[Depends(verify_auth)])
def list_entities(request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    items = _filter_principal_items(_read_all_memories(), principal)
    grouped: Dict[tuple, Dict[str, Any]] = {}
    for item in items:
        md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
        for etype, key in (("user", "user_id"), ("agent", "agent_id"), ("app", "app_id"), ("run", "run_id")):
            value = item.get(key) or md.get(key)
            if not value:
                continue
            key_tuple = (etype, str(value))
            if key_tuple not in grouped:
                grouped[key_tuple] = {
                    "id": str(value),
                    "name": str(value),
                    "type": etype,
                    "total_memories": 0,
                    "totalMemories": 0,
                    "created_at": item.get("created_at"),
                    "updated_at": item.get("updated_at"),
                }
            entry = grouped[key_tuple]
            entry["total_memories"] += 1
            entry["totalMemories"] = entry["total_memories"]
            for stamp_key in ("created_at", "updated_at"):
                stamp = item.get(stamp_key)
                if not stamp:
                    continue
                old = entry.get(stamp_key)
                if not old or str(stamp) > str(old):
                    entry[stamp_key] = stamp
    results = sorted(grouped.values(), key=lambda e: (-int(e["total_memories"]), e["type"], e["id"]))
    total = len(results)
    raw_page = request.query_params.get("page")
    try:
        page = max(1, int(raw_page or 1))
    except (TypeError, ValueError):
        page = 1
    raw_page_size = request.query_params.get("page_size")
    if raw_page_size is None:
        return {"count": total, "total": total, "next": None, "previous": None, "results": results}
    page_size = _clamp_limit(raw_page_size, default=50, maximum=500)
    start = (page - 1) * page_size
    sliced = results[start : start + page_size]
    return {
        "count": len(sliced),
        "total": total,
        "next": page + 1 if start + page_size < total else None,
        "previous": page - 1 if page > 1 else None,
        "results": sliced,
    }


@app.delete("/v1/entities/{entity_type}/{entity_id}/", dependencies=[Depends(verify_auth)])
@app.delete("/v2/entities/{entity_type}/{entity_id}/", dependencies=[Depends(verify_auth)])
def delete_entity(entity_type: str, entity_id: str, request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "delete")
    etype = entity_type.strip().lower()
    eid = entity_id.strip()
    if not eid:
        raise HTTPException(status_code=400, detail="entity_id is required")
    if etype == "app":
        eid = _validate_path_id(_alias_app(eid), "entity_id")
    elif etype == "user":
        eid = _validate_path_id(str(_alias_user(eid)), "entity_id")
    elif etype == "agent":
        eid = _validate_path_id(AGENT_ID_ALIASES.get(eid, eid), "entity_id")
    else:
        eid = _validate_path_id(eid, "entity_id")
    if not principal.get("master") and etype != "app":
        raise HTTPException(status_code=403, detail="Only the master key can delete user/agent/run entities")
    if etype == "app":
        _assert_principal_scope(principal, app_id=eid)
        items = _filter_principal_items(_read_all_memories(), principal)
        victims = [
            m
            for m in items
            if str(((m.get("metadata") or {}).get("app_id")) or m.get("app_id") or "") == eid
        ]
        deleted = 0
        errors: List[Dict[str, str]] = []
        for victim in victims:
            mid = victim.get("id")
            if mid:
                try:
                    safe_mid = _validate_path_id(str(mid), "memory_id")
                    _upstream("DELETE", f"/memories/{safe_mid}")
                    deleted += 1
                except HTTPException as exc:
                    errors.append({"id": str(mid), "error": _sanitize_detail(exc.detail)})
        _invalidate_read_cache()
        audit(_ext_store, principal.get("id") or "master", "delete_entity", f"app:{eid}", {"deleted": deleted, "errors": len(errors)})
        out: Dict[str, Any] = {"message": "Entity deleted", "deleted": deleted}
        if errors:
            out["errors"] = errors
        return out
    if etype not in ("user", "agent", "run"):
        raise HTTPException(
            status_code=400,
            detail="entity_type harus salah satu dari user, agent, app, run",
        )
    try:
        _upstream("DELETE", f"/entities/{etype}/{eid}")
    except HTTPException as exc:
        if exc.status_code != 404:
            raise
    _invalidate_read_cache()
    audit(_ext_store, principal.get("id") or "master", "delete_entity", f"{etype}:{eid}", {})
    return {"message": "Entity deleted"}


# ---------------------------------------------------------------------------
# Extended memory intelligence API (context, profile, documents, relations,
# review, semantic forget, scoped keys, audit, graph)
# ---------------------------------------------------------------------------

def _doc_scope(
    principal: Dict[str, Any],
    *,
    user_id: Optional[str] = None,
    app_id: Optional[str] = None,
) -> tuple[Optional[str], Optional[str]]:
    constraints = _principal_constraints(principal)
    requested_user = str(_alias_user(user_id.strip())) if isinstance(user_id, str) and user_id.strip() else None
    requested_app = _alias_app(app_id.strip()) if isinstance(app_id, str) and app_id.strip() else None
    if requested_user:
        _assert_principal_scope(principal, user_id=requested_user)
    if requested_app:
        _assert_principal_scope(principal, app_id=requested_app)
    return requested_user or constraints.get("user_id"), requested_app or constraints.get("app_id")


@app.get("/v1/context/", dependencies=[Depends(verify_auth)])
@app.get("/v1/context", dependencies=[Depends(verify_auth)])
def get_context(request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    data = _context.list_all()
    if principal.get("master"):
        return data
    constraints = _principal_constraints(principal)
    filtered_scopes = [
        s for s in data.get("scopes") or []
        if (not constraints.get("user_id") or str(_alias_user(str(s.get("user_id") or ""))) == constraints["user_id"])
        and (not constraints.get("app_id") or _alias_app(str(s.get("app_id") or "")) == constraints["app_id"])
    ]
    return {"org": data.get("org"), "scopes": filtered_scopes, "max_chars": data.get("max_chars")}


@app.put("/v1/context/org/", dependencies=[Depends(verify_auth)])
@app.put("/v1/context/org", dependencies=[Depends(verify_auth)])
def put_context_org(body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _require_global_admin(principal)
    try:
        return _context.set_org(
            body.get("text") if isinstance(body, dict) else None,
            actor=str(principal.get("id") or "master"),
        )
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc))


@app.put("/v1/context/scope/", dependencies=[Depends(verify_auth)])
@app.put("/v1/context/scope", dependencies=[Depends(verify_auth)])
def put_context_scope(body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _require_admin(principal)
    raw_user = body.get("user_id") if isinstance(body.get("user_id"), str) else None
    raw_app = body.get("app_id") if isinstance(body.get("app_id"), str) else None
    if not raw_user or not raw_app:
        raise HTTPException(status_code=400, detail="user_id and app_id are required")
    user_id = str(_alias_user(raw_user.strip()))
    app_id = _alias_app(raw_app.strip())
    _assert_principal_scope(principal, user_id=user_id, app_id=app_id)
    try:
        return _context.set_scope(
            user_id, app_id, body.get("text"), actor=str(principal.get("id") or "master")
        )
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc))


@app.delete("/v1/context/scope/", dependencies=[Depends(verify_auth)])
@app.delete("/v1/context/scope", dependencies=[Depends(verify_auth)])
def delete_context_scope(request: Request):
    principal = _principal(request)
    _require_admin(principal)
    raw_user = request.query_params.get("user_id")
    raw_app = request.query_params.get("app_id")
    if not raw_user or not raw_app:
        raise HTTPException(status_code=400, detail="user_id and app_id are required")
    user_id = str(_alias_user(raw_user.strip()))
    app_id = _alias_app(raw_app.strip())
    _assert_principal_scope(principal, user_id=user_id, app_id=app_id)
    removed = _context.delete_scope(
        user_id, app_id, actor=str(principal.get("id") or "master")
    )
    return {"deleted": removed, "user_id": user_id, "app_id": app_id}


def _build_profile_for(
    principal: Dict[str, Any],
    *,
    user_id: str,
    app_id: Optional[str],
    buckets: Optional[List[str]],
    limit: int,
    days: int,
    refresh: bool,
) -> Dict[str, Any]:
    key = json.dumps(
        {
            "principal": principal.get("id"),
            "user_id": user_id,
            "app_id": app_id,
            "buckets": buckets or [],
            "limit": limit,
            "days": days,
        },
        sort_keys=True,
    )
    now = time.monotonic()
    with _profile_cache_lock:
        cached = _profile_cache.get(key)
        if cached and not refresh and now - cached["at"] < ext_config.PROFILE_CACHE_TTL:
            payload = dict(cached["payload"])
            payload["cached"] = True
            return payload
    items = _filter_principal_items(_read_all_memories(), principal)
    hidden = _relations.hidden_memory_ids()
    payload = build_profile(
        items,
        hidden,
        user_id=user_id,
        app_id=app_id,
        buckets=buckets,
        limit=limit,
        days=days,
    )
    payload["cached"] = False
    payload["read_model"] = _read_model_health()
    with _profile_cache_lock:
        if len(_profile_cache) >= 256:
            expired_keys = [
                k for k, v in _profile_cache.items() if now - v["at"] >= ext_config.PROFILE_CACHE_TTL
            ]
            for k in expired_keys:
                _profile_cache.pop(k, None)
        _profile_cache[key] = {"at": now, "payload": payload}
    return payload


@app.post("/v1/profile/", dependencies=[Depends(verify_auth)])
@app.post("/v1/profile", dependencies=[Depends(verify_auth)])
def profile_post(body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    b = body if isinstance(body, dict) else {}
    requested_user = b.get("user_id") if isinstance(b.get("user_id"), str) else None
    requested_app = b.get("app_id") if isinstance(b.get("app_id"), str) else None
    user_id = str(_alias_user((requested_user or principal.get("user_id") or ext_config.DEFAULT_USER_ID).strip()))
    raw_app = (requested_app or principal.get("app_id") or "").strip()
    app_id = _alias_app(raw_app) if raw_app else None
    _assert_principal_scope(principal, user_id=user_id, app_id=app_id)
    raw_buckets = b.get("buckets")
    buckets = None
    if isinstance(raw_buckets, list):
        buckets = [str(x) for x in raw_buckets if str(x).strip()]
    elif isinstance(raw_buckets, str):
        buckets = [x.strip() for x in raw_buckets.split(",") if x.strip()]
    try:
        limit = max(1, min(50, int(b.get("limit") or 12)))
        days = max(1, min(365, int(b.get("days") or 14)))
    except (TypeError, ValueError):
        raise HTTPException(status_code=400, detail="limit and days must be integers")
    return _build_profile_for(
        principal,
        user_id=user_id,
        app_id=app_id,
        buckets=buckets,
        limit=limit,
        days=days,
        refresh=bool(b.get("refresh")),
    )


@app.get("/v1/profile/", dependencies=[Depends(verify_auth)])
@app.get("/v1/profile", dependencies=[Depends(verify_auth)])
def profile_get(
    request: Request,
    user_id: Optional[str] = Query(None),
    app_id: Optional[str] = Query(None),
    limit: int = Query(12, ge=1, le=50),
    days: int = Query(14, ge=1, le=365),
    buckets: Optional[str] = Query(None),
    refresh: bool = Query(False),
):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    resolved_user = str(_alias_user((user_id or principal.get("user_id") or ext_config.DEFAULT_USER_ID).strip()))
    raw_app = (app_id or principal.get("app_id") or "").strip()
    resolved_app = _alias_app(raw_app) if raw_app else None
    _assert_principal_scope(principal, user_id=resolved_user, app_id=resolved_app)
    bucket_list = [x.strip() for x in buckets.split(",") if x.strip()] if buckets else None
    return _build_profile_for(
        principal,
        user_id=resolved_user,
        app_id=resolved_app,
        buckets=bucket_list,
        limit=limit,
        days=days,
        refresh=refresh,
    )


@app.post("/v1/documents/", dependencies=[Depends(verify_auth)])
def create_document(body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "write")
    user_id, app_id = _doc_scope(
        principal,
        user_id=body.get("user_id") if isinstance(body, dict) else None,
        app_id=body.get("app_id") if isinstance(body, dict) else None,
    )
    try:
        result = _documents.create_document(
            body,
            fixed_user_id=user_id or ext_config.DEFAULT_USER_ID,
            fixed_app_id=app_id or ext_config.DEFAULT_APP_ID,
        )
    except DocumentError as exc:
        raise HTTPException(status_code=exc.status_code, detail=exc.message)
    audit(
        _ext_store,
        principal.get("id") or "master",
        "create_document",
        result.get("doc_id") or "",
        {"chunks": result.get("chunk_count"), "title": result.get("title"), "status": result.get("status")},
    )
    return result


@app.get("/v1/documents/", dependencies=[Depends(verify_auth)])
def list_documents(
    request: Request,
    user_id: Optional[str] = Query(None),
    app_id: Optional[str] = Query(None),
    page: int = Query(1, ge=1),
    page_size: int = Query(50, ge=1, le=100),
    q: str = Query(""),
):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    resolved_user, resolved_app = _doc_scope(principal, user_id=user_id, app_id=app_id)
    return _documents.list_documents(
        user_id=resolved_user,
        app_id=resolved_app,
        page=page,
        page_size=page_size,
        query=q,
    )


@app.post("/v1/documents/search/", dependencies=[Depends(verify_auth)])
def search_documents(body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    query = str(body.get("query") or "").strip()
    if not query:
        raise HTTPException(status_code=400, detail="query is required")
    user_id, app_id = _doc_scope(
        principal,
        user_id=body.get("user_id") if isinstance(body, dict) else None,
        app_id=body.get("app_id") if isinstance(body, dict) else None,
    )
    try:
        top_k = max(1, min(100, int(body.get("top_k") or body.get("limit") or 10)))
    except (TypeError, ValueError):
        raise HTTPException(status_code=400, detail="top_k must be an integer")
    threshold = body.get("threshold")
    if threshold is not None:
        try:
            threshold = max(0.0, min(1.0, float(threshold)))
        except (TypeError, ValueError):
            raise HTTPException(status_code=400, detail="threshold must be a number")
    doc_ids = body.get("doc_ids") or body.get("document_ids")
    if isinstance(doc_ids, str):
        doc_ids = [doc_ids]
    if not isinstance(doc_ids, list):
        doc_ids = None
    result = _documents.search_chunks(
        query,
        user_id=user_id,
        app_id=app_id,
        doc_ids=doc_ids,
        top_k=top_k,
        threshold=threshold,
    )
    result.update({"query": query, "count": len(result.get("results") or []), "search_mode": "chunks"})
    return result


@app.get("/v1/documents/{doc_id}/", dependencies=[Depends(verify_auth)])
def get_document(doc_id: str, request: Request, include_chunks: bool = Query(True)):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    user_id, app_id = _doc_scope(principal)
    item = _documents.get_document(doc_id, user_id=user_id, app_id=app_id, include_chunks=include_chunks)
    if not item:
        raise HTTPException(status_code=404, detail="Document not found")
    return item


@app.delete("/v1/documents/{doc_id}/", dependencies=[Depends(verify_auth)])
def delete_document(doc_id: str, request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "delete")
    user_id, app_id = _doc_scope(principal)
    if not _documents.delete_document(doc_id, user_id=user_id, app_id=app_id):
        raise HTTPException(status_code=404, detail="Document not found")
    audit(_ext_store, principal.get("id") or "master", "delete_document", doc_id, {})
    return {"message": "Document deleted", "doc_id": doc_id}


@app.post("/v1/forget/preview/", dependencies=[Depends(verify_auth)])
@app.post("/v1/forget/preview", dependencies=[Depends(verify_auth)])
def forget_preview(body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    query = str(body.get("query") or "").strip()
    if not query:
        raise HTTPException(status_code=400, detail="query is required")
    try:
        limit = max(1, min(50, int(body.get("limit") or body.get("top_k") or 10)))
    except (TypeError, ValueError):
        raise HTTPException(status_code=400, detail="limit must be an integer")
    user_id, app_id = _doc_scope(
        principal,
        user_id=body.get("user_id") if isinstance(body, dict) else None,
        app_id=body.get("app_id") if isinstance(body, dict) else None,
    )
    agent_id = body.get("agent_id") if isinstance(body.get("agent_id"), str) else None
    search_body: Dict[str, Any] = {
        "query": query,
        "top_k": limit,
        "threshold": body.get("threshold"),
        "search_mode": "memories",
        "dedupe": True,
        "include": {"forgotten": False},
    }
    if user_id:
        search_body["user_id"] = user_id
    if app_id:
        search_body["app_id"] = app_id
    if agent_id:
        search_body["agent_id"] = agent_id
    result = _platform_search(search_body, principal=principal)
    candidates = [item for item in result.get("results") or [] if isinstance(item, dict)]
    try:
        ttl_seconds = int(body.get("ttl_seconds") or 900)
    except (TypeError, ValueError):
        raise HTTPException(status_code=400, detail="ttl_seconds must be an integer")
    preview = _relations.create_forget_preview(
        owner_id=str(principal.get("id") or "master"),
        query=query,
        user_id=user_id,
        app_id=app_id,
        agent_id=agent_id,
        candidates=candidates,
        ttl_seconds=ttl_seconds,
    )
    preview["search_time_ms"] = result.get("search_time_ms")
    return preview


@app.post("/v1/forget/execute/", dependencies=[Depends(verify_auth)])
@app.post("/v1/forget/execute", dependencies=[Depends(verify_auth)])
def forget_execute(body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "delete")
    token = str(body.get("token") or "").strip()
    if not token:
        raise HTTPException(status_code=400, detail="token is required (create a preview first)")
    if body.get("confirm") is not True:
        raise HTTPException(status_code=400, detail="confirm must be true")
    preview = _relations.get_forget_preview(token)
    if not preview:
        raise HTTPException(status_code=404, detail="Forget preview not found")
    if preview.get("used_at"):
        raise HTTPException(status_code=409, detail="Forget preview was already used")
    try:
        exp_dt = datetime.fromisoformat(str(preview.get("expires_at")))
        if exp_dt.tzinfo is None:
            exp_dt = exp_dt.replace(tzinfo=timezone.utc)
        if datetime.now(timezone.utc) > exp_dt:
            raise HTTPException(status_code=410, detail="Forget preview expired; create a new preview")
    except ValueError:
        raise HTTPException(status_code=410, detail="Forget preview has an invalid expiry")
    if not principal.get("master") and str(preview.get("owner_id") or "") != str(principal.get("id") or ""):
        raise HTTPException(status_code=403, detail="Forget preview belongs to another key")
    candidates = {str(c.get("id")): c for c in (preview.get("candidates") or []) if c.get("id")}
    requested = body.get("ids")
    if requested is not None:
        if not isinstance(requested, list) or not requested:
            raise HTTPException(status_code=400, detail="ids must be a non-empty list")
        ids = [str(x) for x in requested]
        outside = [x for x in ids if x not in candidates]
        if outside:
            raise HTTPException(status_code=403, detail="Some ids are outside this preview")
    else:
        ids = list(candidates.keys())
    ids = list(dict.fromkeys(ids))[:50]
    if not ids:
        raise HTTPException(status_code=400, detail="Preview has no candidates")
    # Atomically claim the token before deleting so concurrent replays cannot execute twice.
    if not _relations.claim_forget_preview(token):
        raise HTTPException(status_code=409, detail="Forget preview was already used")
    deleted: List[str] = []
    errors: List[Dict[str, str]] = []
    for mid in ids:
        try:
            item = _accessible_memory(mid, principal)
            preview_user = preview.get("user_id")
            preview_app = preview.get("app_id")
            md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
            if preview_user and str(item.get("user_id") or md.get("user_id") or "") != str(preview_user):
                raise HTTPException(status_code=403, detail="Memory is outside the preview scope")
            if preview_app and str(md.get("app_id") or item.get("app_id") or "") != str(preview_app):
                raise HTTPException(status_code=403, detail="Memory is outside the preview scope")
            safe_mid = _validate_path_id(mid, "memory_id")
            _upstream("DELETE", f"/memories/{safe_mid}")
            deleted.append(mid)
        except HTTPException as exc:
            errors.append({"id": mid, "error": _sanitize_detail(exc.detail)})
    _invalidate_read_cache()
    audit(
        _ext_store,
        principal.get("id") or "master",
        "semantic_forget",
        token,
        {"deleted": len(deleted), "errors": len(errors), "query": preview.get("query")},
    )
    return {
        "deleted": len(deleted),
        "deleted_ids": deleted,
        "errors": errors,
        "dry_run": False,
        "token": token,
    }


@app.get("/v1/relations/", dependencies=[Depends(verify_auth)])
@app.get("/v1/relations", dependencies=[Depends(verify_auth)])
def relations_list(
    request: Request,
    status: Optional[str] = Query(None),
    relation: Optional[str] = Query(None),
    memory_id: Optional[str] = Query(None),
    limit: int = Query(100, ge=1, le=500),
    offset: int = Query(0, ge=0),
):
    principal = _principal(request)
    _require_global_admin(principal)
    return _relations.list_relations(
        status=status, relation=relation, memory_id=memory_id, limit=limit, offset=offset
    )


@app.get("/v1/memories/{memory_id}/relations/", dependencies=[Depends(verify_auth)])
@app.get("/v1/memories/{memory_id}/relations", dependencies=[Depends(verify_auth)])
def memory_relations(memory_id: str, request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    safe_id = _validate_path_id(memory_id, "memory_id")
    _accessible_memory(safe_id, principal)
    mem_map = {str(m.get("id")): m for m in _read_all_memories() if m.get("id")}
    out: List[Dict[str, Any]] = []
    for rel in _relations.relations_for(safe_id):
        other = mem_map.get(str(rel.get("memory_id") or ""))
        if other:
            try:
                _assert_memory_access(principal, other)
            except HTTPException:
                continue
            rel = dict(rel)
            rel["memory"] = str(other.get("memory") or "")[:300]
            out.append(rel)
        elif principal.get("master"):
            out.append(rel)
    return {"memory_id": safe_id, "count": len(out), "relations": out}


@app.post("/v1/relations/{relation_id}/review/", dependencies=[Depends(verify_auth)])
@app.post("/v1/relations/{relation_id}/review", dependencies=[Depends(verify_auth)])
def review_relation(relation_id: str, body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _require_global_admin(principal)
    action = str(body.get("action") or "").strip().lower()
    try:
        rel = _relations.set_relation_status(relation_id, action, str(principal.get("id") or "master"))
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc))
    if not rel:
        raise HTTPException(status_code=404, detail="Relation not found")
    _invalidate_read_cache()
    return rel


@app.get("/v1/review/", dependencies=[Depends(verify_auth)])
@app.get("/v1/review", dependencies=[Depends(verify_auth)])
def review_list(
    request: Request,
    status: str = Query("pending"),
    kind: Optional[str] = Query(None),
    limit: int = Query(100, ge=1, le=500),
    offset: int = Query(0, ge=0),
):
    principal = _principal(request)
    _require_global_admin(principal)
    return _relations.list_review(status=status, kind=kind, limit=limit, offset=offset)


@app.post("/v1/review/{review_id}/", dependencies=[Depends(verify_auth)])
@app.post("/v1/review/{review_id}", dependencies=[Depends(verify_auth)])
def review_decide(review_id: str, body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _require_global_admin(principal)
    action = str(body.get("action") or "").strip().lower()
    try:
        item = _relations.decide_review(review_id, action, str(principal.get("id") or "master"))
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc))
    if not item:
        raise HTTPException(status_code=404, detail="Review item not found")
    _invalidate_read_cache()
    return item


@app.get("/v1/graph/", dependencies=[Depends(verify_auth)])
@app.get("/v1/graph", dependencies=[Depends(verify_auth)])
def graph_view(
    request: Request,
    user_id: Optional[str] = Query(None),
    app_id: Optional[str] = Query(None),
    limit: int = Query(300, ge=0, le=5000),
    include_declined: bool = Query(False),
    include_implicit: bool = Query(True),
    include_superseded: bool = Query(True),
    sim_threshold: Optional[float] = Query(None, ge=0.0, le=1.0),
):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    requested_user, requested_app = _doc_scope(principal, user_id=user_id, app_id=app_id)
    items = _filter_principal_items(_read_all_memories(), principal)
    if requested_user:
        items = [it for it in items if str(_alias_user(str(it.get("user_id") or (it.get("metadata") or {}).get("user_id") or ""))) == requested_user]
    if requested_app:
        items = [it for it in items if _alias_app(str((it.get("metadata") or {}).get("app_id") or it.get("app_id") or "")) == requested_app]
    hidden = _relations.hidden_memory_ids()
    if not include_superseded:
        items = [it for it in items if str(it.get("id") or "") not in hidden]
    sorted_items = _sort_by_time_desc(items)
    # limit == 0 requests ALL memories up to the safety ceiling GRAPH_MAX_NODES_ALL.
    effective_limit = int(ext_config.GRAPH_MAX_NODES_ALL) if limit == 0 else int(limit)
    truncated = len(sorted_items) > effective_limit
    selected = sorted_items[:effective_limit]
    selected_ids = [str(it.get("id")) for it in selected if it.get("id")]
    selected_set = set(selected_ids)
    # Fetch scoped relations touching the selected nodes instead of truncating globally.
    relation_rows: List[Dict[str, Any]] = []
    if selected_set:
        rel_limit = 2000 if (limit == 0 or len(selected_set) > 500) else 500
        all_rels = _relations.list_relations(limit=rel_limit, offset=0).get("results") or []
        relation_rows = [
            r for r in all_rels
            if str(r.get("src_id") or "") in selected_set and str(r.get("dst_id") or "") in selected_set
        ]
    threshold = float(sim_threshold) if sim_threshold is not None else float(ext_config.GRAPH_SIM_THRESHOLD)
    sim_pairs = None
    if include_implicit and selected_ids:
        sim_candidates = max(
            int(ext_config.GRAPH_SIMILAR_CANDIDATES),
            len(selected_ids) * max(4, int(ext_config.GRAPH_SIMILAR_PER_NODE) * 2),
        )
        sim_pairs = _ext_store.similar_memory_pairs(
            selected_ids,
            threshold=threshold,
            limit=sim_candidates,
            per_node=int(ext_config.GRAPH_SIMILAR_PER_NODE),
        )
    max_edges = min(4000, max(int(ext_config.GRAPH_MAX_EDGES), int(len(selected_ids) * 2.2)))
    hidden_count = len(hidden) if principal.get("master") else len(hidden & selected_set)
    return build_graph(
        selected,
        relation_rows=relation_rows,
        hidden_ids=hidden,
        include_declined=include_declined,
        include_implicit=include_implicit,
        sim_pairs=sim_pairs,
        sim_threshold=threshold,
        truncated=truncated,
        max_edges=max_edges,
        hidden_total=hidden_count,
    )


@app.get("/v1/audit/", dependencies=[Depends(verify_auth)])
def audit_list(
    request: Request,
    limit: int = Query(50, ge=1, le=200),
    offset: int = Query(0, ge=0),
):
    principal = _principal(request)
    if not principal.get("master"):
        raise HTTPException(status_code=403, detail="Only the master key can read the audit log")
    return list_audit(_ext_store, limit=limit, offset=offset)


@app.get("/v1/access/keys/", dependencies=[Depends(verify_auth)])
def access_keys_list(request: Request, include_revoked: bool = Query(False)):
    principal = _principal(request)
    if not principal.get("master"):
        raise HTTPException(status_code=403, detail="Only the master key can manage access keys")
    return {"results": _keys.list_keys(include_revoked=include_revoked)}


@app.post("/v1/access/keys/", dependencies=[Depends(verify_auth)])
def access_keys_create(body: Dict[str, Any], request: Request):
    principal = _principal(request)
    if not principal.get("master"):
        raise HTTPException(status_code=403, detail="Only the master key can manage access keys")
    scopes = body.get("scopes")
    if isinstance(scopes, str):
        scopes = [x.strip() for x in scopes.split(",") if x.strip()]
    if not isinstance(scopes, list):
        raise HTTPException(status_code=400, detail="scopes must be a list")
    try:
        return _keys.create_key(
            name=str(body.get("name") or ""),
            scopes=[str(x) for x in scopes],
            user_id=str(_alias_user(body["user_id"].strip())) if isinstance(body.get("user_id"), str) and body["user_id"].strip() else None,
            app_id=_alias_app(body["app_id"].strip()) if isinstance(body.get("app_id"), str) and body["app_id"].strip() else None,
            expires_in_days=body.get("expires_in_days"),
            actor=str(principal.get("id") or "master"),
        )
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc))


@app.delete("/v1/access/keys/{key_id}/", dependencies=[Depends(verify_auth)])
def access_keys_revoke(key_id: str, request: Request):
    principal = _principal(request)
    if not principal.get("master"):
        raise HTTPException(status_code=403, detail="Only the master key can manage access keys")
    if not _keys.revoke_key(key_id, actor=str(principal.get("id") or "master")):
        raise HTTPException(status_code=404, detail="Access key not found")
    return {"message": "Access key revoked", "id": key_id}


@app.get("/v1/dreaming/status/", dependencies=[Depends(verify_auth)])
@app.get("/v1/dreaming/status", dependencies=[Depends(verify_auth)])
def dreaming_status(request: Request):
    principal = _principal(request)
    _require_global_admin(principal)
    if _dreaming is None:
        return {"enabled": False, "running": False, "runs": 0}
    return _dreaming.status()


@app.post("/v1/dreaming/run/", dependencies=[Depends(verify_auth)])
@app.post("/v1/dreaming/run", dependencies=[Depends(verify_auth)])
def dreaming_run(body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _require_global_admin(principal)
    if _dreaming is None:
        raise HTTPException(status_code=503, detail="Dreaming worker is not initialised")
    dry_run = bool(body.get("dry_run")) if isinstance(body, dict) else False
    try:
        stats = _dreaming.run_once(dry_run=dry_run)
    except Exception as exc:
        raise HTTPException(status_code=503, detail=f"Dreaming cycle failed: {type(exc).__name__}")
    if not dry_run:
        with _profile_cache_lock:
            _profile_cache.clear()
    audit(_ext_store, principal.get("id") or "master", "dreaming_run", "manual", {"dry_run": dry_run})
    return stats


@app.get("/v1/memories/{memory_id}/validity/", dependencies=[Depends(verify_auth)])
@app.get("/v1/memories/{memory_id}/validity", dependencies=[Depends(verify_auth)])
def memory_validity(memory_id: str, request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    safe_id = _validate_path_id(memory_id, "memory_id")
    mem = _accessible_memory(safe_id, principal)
    return _relations.get_validity(safe_id, fallback_created_at=mem.get("created_at"))


@app.get("/v1/core/", dependencies=[Depends(verify_auth)])
@app.get("/v1/core", dependencies=[Depends(verify_auth)])
def core_memory_list(
    request: Request,
    user_id: Optional[str] = Query(None),
    app_id: Optional[str] = Query(None),
):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    eff_user, eff_app = _doc_scope(principal, user_id=user_id, app_id=app_id)
    if not eff_user:
        eff_user = ext_config.DEFAULT_USER_ID
    return _core_memory.list_blocks(eff_user, app_id=eff_app)


@app.get("/v1/core/{block}/", dependencies=[Depends(verify_auth)])
@app.get("/v1/core/{block}", dependencies=[Depends(verify_auth)])
def core_memory_get(
    block: str,
    request: Request,
    user_id: Optional[str] = Query(None),
    app_id: Optional[str] = Query(None),
):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    eff_user, eff_app = _doc_scope(principal, user_id=user_id, app_id=app_id)
    if not eff_user:
        eff_user = ext_config.DEFAULT_USER_ID
    try:
        item = _core_memory.get_block(eff_user, block, app_id=eff_app)
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc))
    if not item:
        raise HTTPException(status_code=404, detail="Core memory block not found")
    return item


@app.put("/v1/core/{block}/", dependencies=[Depends(verify_auth)])
@app.put("/v1/core/{block}", dependencies=[Depends(verify_auth)])
def core_memory_put(block: str, body: Dict[str, Any], request: Request):
    principal = _principal(request)
    _enforce_scope(principal, "write")
    eff_user, eff_app = _doc_scope(
        principal,
        user_id=body.get("user_id") if isinstance(body, dict) else None,
        app_id=body.get("app_id") if isinstance(body, dict) else None,
    )
    if not eff_user:
        eff_user = ext_config.DEFAULT_USER_ID
    try:
        return _core_memory.set_block(
            eff_user,
            block,
            body.get("text") if isinstance(body, dict) else "",
            app_id=eff_app,
            actor=str(principal.get("id") or "master"),
        )
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc))


@app.delete("/v1/core/{block}/", dependencies=[Depends(verify_auth)])
@app.delete("/v1/core/{block}", dependencies=[Depends(verify_auth)])
def core_memory_delete(
    block: str,
    request: Request,
    user_id: Optional[str] = Query(None),
    app_id: Optional[str] = Query(None),
):
    principal = _principal(request)
    _enforce_scope(principal, "delete")
    eff_user, eff_app = _doc_scope(principal, user_id=user_id, app_id=app_id)
    if not eff_user:
        eff_user = ext_config.DEFAULT_USER_ID
    try:
        deleted = _core_memory.delete_block(
            eff_user,
            block,
            app_id=eff_app,
            actor=str(principal.get("id") or "master"),
        )
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc))
    if not deleted:
        raise HTTPException(status_code=404, detail="Core memory block not found")
    return {"deleted": True, "block": block}


@app.get("/v1/reflect/", dependencies=[Depends(verify_auth)])
@app.get("/v1/reflect", dependencies=[Depends(verify_auth)])
@app.post("/v1/reflect/", dependencies=[Depends(verify_auth)])
@app.post("/v1/reflect", dependencies=[Depends(verify_auth)])
def reflect_endpoint(
    request: Request,
    user_id: Optional[str] = Query(None),
    app_id: Optional[str] = Query(None),
    min_cluster: int = Query(2, ge=2, le=10),
    limit: int = Query(12, ge=1, le=50),
):
    principal = _principal(request)
    _enforce_scope(principal, "read")
    eff_user, eff_app = _doc_scope(principal, user_id=user_id, app_id=app_id)
    items = _read_all_memories()
    hidden = _relations.hidden_memory_ids()
    return reflect_memories(
        items,
        user_id=eff_user,
        app_id=eff_app,
        min_cluster=min_cluster,
        limit=limit,
        hidden_ids=hidden,
    )


@app.api_route(
    "/{full_path:path}",
    methods=["GET", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "HEAD"],
)
async def official_passthrough(full_path: str, request: Request):
    """Teruskan endpoint asli Mem0 OSS (auth, api-keys, requests, configure,
    memories native, entities) tanpa mengubah status/header agar dashboard
    resmi dan klien API resmi bekerja di belakang gateway."""
    if full_path.startswith("/") or "\\" in full_path or ".." in full_path.split("/"):
        return JSONResponse({"detail": "Invalid path"}, status_code=400)
    target = f"/{full_path}"
    if request.url.query:
        target = f"{target}?{request.url.query}"
    headers: Dict[str, str] = {}
    for key, value in request.headers.items():
        if key.lower() in _HOP_BY_HOP_HEADERS:
            continue
        headers[key] = value
    body = await request.body()
    if request.method == "POST" and full_path.strip("/") == "memories" and body:
        try:
            parsed_body = json.loads(body)
        except Exception:
            parsed_body = None
        if isinstance(parsed_body, dict) and _message_body_kind(parsed_body):
            body = json.dumps(parsed_body, ensure_ascii=False).encode("utf-8")

    def _call() -> httpx.Response:
        return _client.request(
            request.method,
            target,
            content=body if body else None,
            headers=headers,
            timeout=UPSTREAM_TIMEOUT,
        )

    try:
        resp = await asyncio.to_thread(_call)
    except httpx.TimeoutException:
        return JSONResponse({"detail": "Server Mem0 resmi tidak merespons (timeout)."}, status_code=504)
    except httpx.HTTPError as exc:
        return JSONResponse(
            {"detail": f"Server Mem0 resmi tidak dapat dihubungi: {type(exc).__name__}"},
            status_code=502,
        )
    response_headers: Dict[str, str] = {}
    for key, value in resp.headers.items():
        if key.lower() in {"content-length", "content-encoding", "transfer-encoding", "connection"}:
            continue
        response_headers[key] = value
    if (
        request.method == "POST"
        and full_path.strip("/") == "configure"
        and 200 <= resp.status_code < 300
    ):
        _invalidate_config_summary()
    return Response(content=resp.content, status_code=resp.status_code, headers=response_headers)


# Wire relation lookups to the read-model cache and start the opt-in
# consolidation worker.  The worker is intentionally suggestion-only.
_relations.memory_lookup = _find_memory
_dreaming = DreamingWorker(
    lambda: _read_all_memories(force=True),
    _ext_store,
    hidden_ids_cb=_relations.hidden_memory_ids,
)
if ext_config.DREAMING_ENABLED:
    _dreaming.start()


@app.on_event("shutdown")
def _shutdown() -> None:
    if _dreaming is not None:
        _dreaming.stop(timeout=2.0)
    _ADD_EXECUTOR.shutdown(wait=False)
    try:
        _ext_store.close()
    except Exception:
        pass
    try:
        _client.close()
    except Exception:
        pass
