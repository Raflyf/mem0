"""Shared configuration helpers for the extended Mem0 gateway."""
from __future__ import annotations

import os
from typing import List


def env_bool(name: str, default: bool) -> bool:
    raw = os.environ.get(name)
    if raw is None:
        return default
    return raw.strip().lower() in ("1", "true", "yes", "on", "y")


def env_float(name: str, default: float) -> float:
    try:
        return float(os.environ.get(name, "") or default)
    except (TypeError, ValueError):
        return default


def env_int(name: str, default: int) -> int:
    try:
        return int(os.environ.get(name, "") or default)
    except (TypeError, ValueError):
        return default


def env_csv(name: str, default: str = "") -> List[str]:
    raw = os.environ.get(name, default) or ""
    return [item.strip() for item in raw.split(",") if item.strip()]


EXTENSION_VERSION = "1.3.1"
DEFAULT_USER_ID = os.environ.get("MEM0_DEFAULT_USER_ID", "rafly")
DEFAULT_APP_ID = os.environ.get("MEM0_DEFAULT_APP_ID", "rafly-workspace")

EMBED_DIMS = max(8, env_int("MEM0_EMBED_DIMS", env_int("MEM0_LOCAL_EMBED_DIMS", 768)))
EMBED_MODEL = os.environ.get("MEM0_EMBED_MODEL", "Qwen3-Embedding-0.6B")
EMBED_URL = os.environ.get("MEM0_EMBED_URL", "").strip()
EMBED_API_KEY = os.environ.get("MEM0_EMBED_API_KEY", "").strip()
EMBED_TIMEOUT = env_float("MEM0_EMBED_TIMEOUT", 45.0)

READ_CACHE_TTL = max(1.0, env_float("MEM0_READ_CACHE_TTL", 20.0))
PROFILE_CACHE_TTL = max(1.0, env_float("MEM0_PROFILE_CACHE_TTL", 60.0))
HIDE_SUPERSEDED = env_bool("MEM0_HIDE_SUPERSEDED", True)
RECENCY_BOOST = env_bool("MEM0_RECENCY_BOOST", True)
RERANK_DEDUPE_THRESHOLD = min(1.0, max(0.5, env_float("MEM0_RERANK_DEDUPE_THRESHOLD", 0.82)))
DIVERSITY_ENABLED = env_bool("MEM0_SEARCH_DIVERSITY", True)
# Above this corpus size, post-add relation proposals only use extraction hints
# instead of scanning every memory lexically.
RELATION_MAX_ITEMS = max(100, env_int("MEM0_RELATION_MAX_ITEMS", 5000))

DOC_MAX_CHARS = max(10_000, env_int("MEM0_DOC_MAX_CHARS", 2_000_000))
DOC_CHUNK_SIZE = min(4000, max(300, env_int("MEM0_DOC_CHUNK_SIZE", 1100)))
DOC_CHUNK_OVERLAP = min(500, max(0, env_int("MEM0_DOC_CHUNK_OVERLAP", 150)))
DOC_EMBED_BATCH = min(16, max(1, env_int("MEM0_DOC_EMBED_BATCH", 4)))
DOC_SEARCH_VECTOR_K = min(200, max(10, env_int("MEM0_DOC_SEARCH_VECTOR_K", 60)))
DOC_SEARCH_LEXICAL_K = min(200, max(10, env_int("MEM0_DOC_SEARCH_LEXICAL_K", 60)))

DREAMING_ENABLED = env_bool("MEM0_DREAMING_ENABLED", False)
DREAMING_INTERVAL = max(60.0, env_float("MEM0_DREAMING_INTERVAL", 900.0))
DREAMING_MAX_REVIEWS = max(1, env_int("MEM0_DREAMING_MAX_REVIEWS", 25))
DREAMING_SESSION_DAYS = max(1, env_int("MEM0_DREAMING_SESSION_DAYS", 30))
DREAMING_DUP_THRESHOLD = min(1.0, max(0.5, env_float("MEM0_DREAMING_DUP_THRESHOLD", 0.72)))

GRAPH_SIM_THRESHOLD = min(1.0, max(0.05, env_float("MEM0_GRAPH_SIM_THRESHOLD", 0.64)))
GRAPH_LEXICAL_THRESHOLD = min(1.0, max(0.05, env_float("MEM0_GRAPH_LEXICAL_THRESHOLD", 0.34)))
GRAPH_MAX_EDGES = max(0, env_int("MEM0_GRAPH_MAX_EDGES", 1400))
GRAPH_SIMILAR_PER_NODE = max(0, env_int("MEM0_GRAPH_SIMILAR_PER_NODE", 3))
GRAPH_SIMILAR_CANDIDATES = max(10, env_int("MEM0_GRAPH_SIMILAR_CANDIDATES", 2400))
GRAPH_MAX_NODES_ALL = max(1000, env_int("MEM0_GRAPH_MAX_NODES_ALL", 5000))
GRAPH_FILE_GROUP_MAX = max(2, env_int("MEM0_GRAPH_FILE_GROUP_MAX", 10))
GRAPH_PROJECT_GROUP_MAX = max(2, env_int("MEM0_GRAPH_PROJECT_GROUP_MAX", 12))

CONTEXT_MAX_CHARS = max(200, env_int("MEM0_CONTEXT_MAX_CHARS", 1500))
CORE_MEMORY_MAX_CHARS = max(200, env_int("MEM0_CORE_MEMORY_MAX_CHARS", 1200))
PROMPT_MAX_CHARS = max(1000, env_int("MEM0_PROMPT_MAX_CHARS", 4000))
HYBRID_MEMORY_SEARCH = env_bool("MEM0_HYBRID_MEMORY_SEARCH", True)
HYBRID_LEXICAL_WEIGHT = max(0.0, min(2.0, env_float("MEM0_HYBRID_LEXICAL_WEIGHT", 0.9)))
EXPAND_WORKSPACE_APP = env_bool("MEM0_EXPAND_WORKSPACE_APP", False)
NORMALIZE_MEMORY_KIND = env_bool("MEM0_NORMALIZE_MEMORY_KIND", True)
VERSION_FRESHNESS = env_bool("MEM0_VERSION_FRESHNESS", True)

ALLOWED_SCOPES = {"read", "write", "delete", "admin", "*"}
