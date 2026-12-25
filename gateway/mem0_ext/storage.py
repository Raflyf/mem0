"""Storage adapters for the gateway.

Two clearly separated responsibilities live here:

* ``ReadModel`` reads ``public.memories`` from Postgres through the optional
  ``MEM0_DB_DSN`` connection.  The production role only needs SELECT on
  ``public.memories`` plus ownership of ``mem0_ext``.
* ``ExtensionStore`` persists gateway-owned data (context, profile summaries,
  relations/review, documents/chunks, scoped keys, audit).  It uses Postgres
  when ``MEM0_DB_DSN`` is set and falls back to a local SQLite file so the
  gateway still boots on a laptop or during a database outage.
"""
from __future__ import annotations

import json
import logging
import os
import queue
import sqlite3
import threading
import time
import uuid
from contextlib import contextmanager
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Dict, Iterable, Iterator, List, Optional, Sequence, Tuple

import httpx

from . import config

LOG = logging.getLogger("mem0_ext.storage")

RESERVED_PAYLOAD_KEYS = {
    "data",
    "user_id",
    "agent_id",
    "run_id",
    "hash",
    "created_at",
    "updated_at",
    "expiration_date",
}


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def new_id(prefix: str = "ext") -> str:
    return f"{prefix}_{uuid.uuid4().hex[:16]}"


def jdump(value: Any) -> str:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), default=str)


def jload(value: Any, default: Any = None) -> Any:
    if value is None:
        return default
    if isinstance(value, (dict, list)):
        return value
    if isinstance(value, (bytes, bytearray)):
        value = value.decode("utf-8", errors="replace")
    if isinstance(value, str):
        if not value.strip():
            return default
        try:
            return json.loads(value)
        except (TypeError, ValueError):
            return default
    return default


def serialize_memory_row(memory_id: Any, payload: Any) -> Dict[str, Any]:
    """Mirror upstream server/main.py ``_serialize_memory``."""
    if isinstance(payload, str):
        payload = jload(payload, {}) or {}
    if not isinstance(payload, dict):
        payload = {}
    metadata = {k: v for k, v in payload.items() if k not in RESERVED_PAYLOAD_KEYS}
    return {
        "id": str(memory_id),
        "memory": payload.get("data"),
        "user_id": payload.get("user_id"),
        "agent_id": payload.get("agent_id"),
        "run_id": payload.get("run_id"),
        "hash": payload.get("hash"),
        "expiration_date": payload.get("expiration_date"),
        "metadata": metadata,
        "created_at": payload.get("created_at"),
        "updated_at": payload.get("updated_at"),
    }


def default_sqlite_path() -> str:
    configured = os.environ.get("MEM0_EXT_DB_PATH", "").strip()
    if configured:
        return configured
    preferred = Path("/data/mem0/extensions/gateway.db")
    if preferred.parent.exists() and os.access(preferred.parent, os.W_OK):
        return str(preferred)
    return str(Path.home() / ".mem0" / "gateway-ext.db")


class _PgPool:
    """Tiny thread-safe psycopg3 connection pool (no extra dependency)."""

    def __init__(self, dsn: str, size: int = 6):
        import psycopg  # imported lazily

        self._psycopg = psycopg
        self._dsn = dsn
        self._size = max(1, size)
        self._idle: "queue.LifoQueue[Any]" = queue.LifoQueue()
        self._lock = threading.Lock()
        self._open = 0

    def _new(self):
        return self._psycopg.connect(
            self._dsn,
            autocommit=True,
            connect_timeout=5,
            application_name="mem0-gateway-ext",
        )

    @contextmanager
    def connection(self) -> Iterator[Any]:
        conn = None
        try:
            conn = self._idle.get_nowait()
        except queue.Empty:
            with self._lock:
                if self._open < self._size:
                    self._open += 1
                    create = True
                else:
                    create = False
            if create:
                try:
                    conn = self._new()
                except Exception:
                    with self._lock:
                        self._open -= 1
                    raise
            else:
                try:
                    conn = self._idle.get(timeout=8)
                except queue.Empty as exc:
                    raise RuntimeError("Postgres connection pool exhausted") from exc
        if getattr(conn, "closed", False) or getattr(conn, "broken", False):
            self._discard(conn)
            conn = self._new()
        try:
            yield conn
        except Exception:
            broken = getattr(conn, "closed", True) or getattr(conn, "broken", False)
            if broken:
                self._discard(conn)
                conn = None
            raise
        finally:
            if conn is not None:
                if getattr(conn, "closed", False) or getattr(conn, "broken", False):
                    self._discard(conn)
                else:
                    self._idle.put(conn)

    def _discard(self, conn: Any) -> None:
        try:
            conn.close()
        except Exception:
            pass
        with self._lock:
            self._open = max(0, self._open - 1)

    def close(self) -> None:
        while True:
            try:
                conn = self._idle.get_nowait()
            except queue.Empty:
                break
            self._discard(conn)


SCHEMA_TABLES = (
    """
    CREATE TABLE IF NOT EXISTS {p}context_entries (
        scope_key TEXT PRIMARY KEY,
        kind TEXT NOT NULL,
        user_id TEXT,
        app_id TEXT,
        text TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )
    """,
    """
    CREATE TABLE IF NOT EXISTS {p}scoped_keys (
        id TEXT PRIMARY KEY,
        key_hash TEXT UNIQUE NOT NULL,
        name TEXT NOT NULL,
        scopes TEXT NOT NULL,
        user_id TEXT,
        app_id TEXT,
        created_at TEXT NOT NULL,
        expires_at TEXT,
        revoked_at TEXT,
        last_used_at TEXT
    )
    """,
    """
    CREATE TABLE IF NOT EXISTS {p}audit_log (
        id TEXT PRIMARY KEY,
        actor TEXT,
        action TEXT NOT NULL,
        target TEXT,
        detail TEXT,
        created_at TEXT NOT NULL
    )
    """,
    """
    CREATE TABLE IF NOT EXISTS {p}relations (
        id TEXT PRIMARY KEY,
        src_id TEXT NOT NULL,
        dst_id TEXT NOT NULL,
        relation TEXT NOT NULL,
        confidence REAL DEFAULT 0,
        status TEXT NOT NULL DEFAULT 'suggested',
        reason TEXT,
        created_at TEXT NOT NULL,
        decided_at TEXT
    )
    """,
    """
    CREATE TABLE IF NOT EXISTS {p}review_queue (
        id TEXT PRIMARY KEY,
        kind TEXT NOT NULL,
        memory_id TEXT,
        relation_id TEXT,
        payload TEXT,
        status TEXT NOT NULL DEFAULT 'pending',
        created_at TEXT NOT NULL,
        decided_at TEXT
    )
    """,
    """
    CREATE TABLE IF NOT EXISTS {p}forget_previews (
        token TEXT PRIMARY KEY,
        owner_id TEXT,
        user_id TEXT,
        app_id TEXT,
        agent_id TEXT,
        query TEXT NOT NULL,
        candidates TEXT NOT NULL,
        created_at TEXT NOT NULL,
        expires_at TEXT NOT NULL,
        used_at TEXT
    )
    """,
    """
    CREATE TABLE IF NOT EXISTS {p}documents (
        doc_id TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        app_id TEXT NOT NULL,
        title TEXT NOT NULL,
        source TEXT,
        mime_type TEXT,
        metadata TEXT,
        status TEXT NOT NULL,
        chunk_count INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )
    """,
    """
    CREATE TABLE IF NOT EXISTS {p}document_chunks (
        id TEXT PRIMARY KEY,
        doc_id TEXT NOT NULL,
        chunk_index INTEGER NOT NULL,
        content TEXT NOT NULL,
        embedding TEXT,
        metadata TEXT,
        created_at TEXT NOT NULL
    )
    """,
    """
    CREATE TABLE IF NOT EXISTS {p}profile_summaries (
        user_id TEXT NOT NULL,
        app_id TEXT NOT NULL,
        bucket TEXT NOT NULL,
        summary TEXT NOT NULL,
        memory_count INTEGER DEFAULT 0,
        updated_at TEXT NOT NULL,
        PRIMARY KEY (user_id, app_id, bucket)
    )
    """,
    """
    CREATE TABLE IF NOT EXISTS {p}memory_validity (
        memory_id TEXT PRIMARY KEY,
        valid_from TEXT,
        valid_until TEXT,
        superseded_by TEXT,
        updated_at TEXT NOT NULL
    )
    """,
)

# Index names are intentionally unqualified: Postgres rejects
# ``CREATE INDEX mem0_ext.idx_...`` (the schema comes from the table).
INDEX_STATEMENTS = (
    "CREATE INDEX IF NOT EXISTS idx_relations_src ON {p}relations (src_id)",
    "CREATE INDEX IF NOT EXISTS idx_relations_dst ON {p}relations (dst_id)",
    "CREATE INDEX IF NOT EXISTS idx_review_status ON {p}review_queue (status, kind)",
    "CREATE INDEX IF NOT EXISTS idx_chunks_doc ON {p}document_chunks (doc_id, chunk_index)",
    "CREATE INDEX IF NOT EXISTS idx_documents_scope ON {p}documents (user_id, app_id)",
    "CREATE INDEX IF NOT EXISTS idx_audit_created ON {p}audit_log (created_at)",
    "CREATE INDEX IF NOT EXISTS idx_validity_until ON {p}memory_validity (valid_until)",
)


class ExtensionStore:
    """Cross-dialect persistence for gateway-owned tables."""

    def __init__(self, dsn: str = "", sqlite_path: Optional[str] = None):
        self.dsn = (dsn or "").strip()
        self.sqlite_path = sqlite_path or default_sqlite_path()
        self.dialect = "sqlite"
        self.db_error: Optional[str] = None
        self._sqlite: Optional[sqlite3.Connection] = None
        self._lock = threading.RLock()
        self._pg: Optional[_PgPool] = None
        self.embedding_sql_type = "TEXT"
        if self.dsn:
            try:
                self._pg = _PgPool(self.dsn)
                with self._pg.connection() as conn:
                    conn.execute("SELECT 1")
                self.dialect = "postgres"
            except Exception as exc:  # pragma: no cover - depends on environment
                self.db_error = f"{type(exc).__name__}: {str(exc)[:220]}"
                LOG.warning("Postgres unavailable, using SQLite extension store: %s", self.db_error)
                self._pg = None
        if self.dialect == "sqlite":
            self._open_sqlite()
        self.init_schema()

    def _open_sqlite(self) -> None:
        path = Path(self.sqlite_path)
        path.parent.mkdir(parents=True, exist_ok=True)
        self._sqlite = sqlite3.connect(str(path), check_same_thread=False, timeout=10)
        try:
            os.chmod(path, 0o600)
        except OSError:
            pass
        self._sqlite.row_factory = sqlite3.Row
        self._sqlite.execute("PRAGMA journal_mode=WAL")
        self._sqlite.execute("PRAGMA busy_timeout=5000")
        self._sqlite.execute("PRAGMA foreign_keys=ON")

    @property
    def is_postgres(self) -> bool:
        return self.dialect == "postgres" and self._pg is not None

    def _prefix(self) -> str:
        return "mem0_ext." if self.is_postgres else ""

    def _q(self, sql: str) -> str:
        return sql.replace("?", "%s") if self.is_postgres else sql

    def init_schema(self) -> None:
        if self.is_postgres:
            try:
                with self._pg.connection() as conn:
                    conn.execute("CREATE SCHEMA IF NOT EXISTS mem0_ext")
                    for stmt in SCHEMA_TABLES:
                        conn.execute(stmt.format(p=self._prefix()))
                    for stmt in INDEX_STATEMENTS:
                        conn.execute(stmt.format(p=self._prefix()))
                    # The vector column is added as a real pgvector column so
                    # HNSW can be used; keep code paths compatible with a
                    # pre-existing plain TEXT column as well.
                    try:
                        conn.execute(
                            f"ALTER TABLE {self._prefix()}document_chunks "
                            f"ALTER COLUMN embedding TYPE vector({config.EMBED_DIMS}) USING embedding::vector"
                        )
                        self.embedding_sql_type = f"vector({config.EMBED_DIMS})"
                    except Exception:
                        # Already a vector column (or table just created with
                        # TEXT and empty): switch the type when possible.
                        try:
                            conn.execute(
                                f"ALTER TABLE {self._prefix()}document_chunks "
                                f"ALTER COLUMN embedding TYPE vector({config.EMBED_DIMS})"
                            )
                            self.embedding_sql_type = f"vector({config.EMBED_DIMS})"
                        except Exception:
                            pass
                    if self.embedding_sql_type.startswith("vector"):
                        try:
                            conn.execute(
                                f"CREATE INDEX IF NOT EXISTS mem0_ext_chunks_embedding_hnsw "
                                f"ON {self._prefix()}document_chunks "
                                f"USING hnsw (embedding vector_cosine_ops)"
                            )
                        except Exception as exc:  # pragma: no cover
                            LOG.warning("Could not create chunk HNSW index: %s", str(exc)[:160])
                    try:
                        conn.execute(
                            f"CREATE INDEX IF NOT EXISTS mem0_ext_chunks_tsv_gin "
                            f"ON {self._prefix()}document_chunks "
                            f"USING gin (to_tsvector('simple', content))"
                        )
                    except Exception as exc:  # pragma: no cover
                        LOG.warning("Could not create chunk FTS index: %s", str(exc)[:160])
            except Exception as exc:  # pragma: no cover
                self.db_error = f"{type(exc).__name__}: {str(exc)[:220]}"
                LOG.warning("Postgres extension schema init failed, falling back to SQLite: %s", self.db_error)
                if self._pg is not None:
                    self._pg.close()
                self._pg = None
                self.dialect = "sqlite"
                self._open_sqlite()
        if self.dialect == "sqlite":
            with self._lock:
                for stmt in SCHEMA_TABLES:
                    self._sqlite.execute(stmt.format(p=""))
                for stmt in INDEX_STATEMENTS:
                    self._sqlite.execute(stmt.format(p=""))
                self._sqlite.commit()

    def execute(self, sql: str, params: Sequence[Any] = ()) -> int:
        statement = self._q(sql.format(p=self._prefix()))
        if self.is_postgres:
            with self._pg.connection() as conn:
                with conn.cursor() as cur:
                    cur.execute(statement, tuple(params))
                    return cur.rowcount
        with self._lock:
            cur = self._sqlite.execute(statement, tuple(params))
            self._sqlite.commit()
            return cur.rowcount

    def executemany(self, sql: str, rows: Iterable[Sequence[Any]]) -> None:
        statement = self._q(sql.format(p=self._prefix()))
        data = [tuple(r) for r in rows]
        if not data:
            return
        if self.is_postgres:
            with self._pg.connection() as conn:
                with conn.cursor() as cur:
                    cur.executemany(statement, data)
            return
        with self._lock:
            self._sqlite.executemany(statement, data)
            self._sqlite.commit()

    def query(self, sql: str, params: Sequence[Any] = ()) -> List[Dict[str, Any]]:
        statement = self._q(sql.format(p=self._prefix()))
        if self.is_postgres:
            from psycopg.rows import dict_row

            with self._pg.connection() as conn:
                with conn.cursor(row_factory=dict_row) as cur:
                    cur.execute(statement, tuple(params))
                    return [dict(r) for r in cur.fetchall()]
        with self._lock:
            rows = self._sqlite.execute(statement, tuple(params)).fetchall()
            return [dict(r) for r in rows]

    def query_one(self, sql: str, params: Sequence[Any] = ()) -> Optional[Dict[str, Any]]:
        rows = self.query(sql, params)
        return rows[0] if rows else None

    def read_memories(self) -> Optional[List[Dict[str, Any]]]:
        """Read every upstream memory from Postgres, bypassing the 1000 cap."""
        if not self.is_postgres:
            return None
        try:
            with self._pg.connection() as conn:
                with conn.cursor() as cur:
                    cur.execute("SELECT id::text, payload FROM public.memories")
                    rows = cur.fetchall()
            return [serialize_memory_row(r[0], r[1]) for r in rows]
        except Exception as exc:  # pragma: no cover - requires DB
            LOG.warning("Read-model query failed: %s", str(exc)[:200])
            raise

    def _similar_pairs_numpy(
        self,
        cur: Any,
        uuid_ids: Sequence[str],
        *,
        threshold: float,
        limit: int,
        per_node: Optional[int],
    ) -> Optional[List[Tuple[str, str, float]]]:
        """Exact cosine similarity on selected vectors via BLAS (~0.5s for 1,200 nodes)."""
        try:
            import numpy as np  # type: ignore[import-not-found]
        except Exception:
            return None
        cur.execute(
            """
            SELECT id::text, vector::real[]
            FROM public.memories
            WHERE id = ANY(%s::uuid[]) AND vector IS NOT NULL
            """,
            (list(uuid_ids),),
        )
        rows = cur.fetchall()
        if len(rows) < 2:
            return []
        dim: Optional[int] = None
        ids_v: List[str] = []
        vecs: List[Any] = []
        for mid, vec in rows:
            if not vec:
                continue
            if dim is None:
                dim = len(vec)
            elif len(vec) != dim:
                continue
            ids_v.append(str(mid))
            vecs.append(vec)
        n = len(ids_v)
        if n < 2:
            return []
        mat = np.asarray(vecs, dtype=np.float32)
        norms = np.linalg.norm(mat, axis=1, keepdims=True)
        norms[norms == 0] = 1.0
        mat /= norms
        sims = mat @ mat.T
        np.fill_diagonal(sims, -1.0)

        if per_node is not None and int(per_node) > 0:
            k_per = max(1, min(12, int(per_node) * 2))
            k_take = min(k_per, n - 1)
            if k_take < n - 1:
                cand_idx = np.argpartition(sims, -k_take, axis=1)[:, -k_take:]
            else:
                cand_idx = np.broadcast_to(np.arange(n), (n, n))
            # Track (max_sim, best_per_node_rank) so rank-0 closest links are never starved.
            pairs: Dict[Tuple[str, str], Tuple[float, int]] = {}
            for i in range(n):
                ui = ids_v[i]
                row_sims = sims[i]
                hits = [
                    (float(row_sims[int(j)]), int(j))
                    for j in cand_idx[i]
                    if int(j) != i and float(row_sims[int(j)]) >= threshold
                ]
                hits.sort(key=lambda item: item[0], reverse=True)
                for rank, (sim_val, j) in enumerate(hits[:k_per]):
                    vj = ids_v[j]
                    key = (ui, vj) if ui < vj else (vj, ui)
                    prev = pairs.get(key)
                    if prev is None:
                        pairs[key] = (sim_val, rank)
                    else:
                        pairs[key] = (max(prev[0], sim_val), min(prev[1], rank))
            if len(pairs) > limit:
                kept = sorted(
                    ((u, v, sv, rk) for (u, v), (sv, rk) in pairs.items()),
                    key=lambda item: (item[3], -item[2]),
                )[:limit]
                kept.sort(key=lambda item: item[2], reverse=True)
                return [(u, v, sv) for u, v, sv, _ in kept]
            return sorted(
                ((u, v, sv) for (u, v), (sv, _) in pairs.items()),
                key=lambda item: item[2],
                reverse=True,
            )

        iu, iv = np.where(np.triu(sims, k=1) >= threshold)
        if len(iu) == 0:
            return []
        vals = sims[iu, iv]
        if len(vals) > limit:
            top = np.argpartition(vals, -limit)[-limit:]
            iu, iv, vals = iu[top], iv[top], vals[top]
        order = np.argsort(-vals)
        return [(ids_v[int(iu[idx])], ids_v[int(iv[idx])], float(vals[idx])) for idx in order]

    def _similar_pairs_hnsw(
        self,
        conn: Any,
        uuid_ids: Sequence[str],
        *,
        threshold: float,
        limit: int,
        per_node: Optional[int],
    ) -> List[Tuple[str, str, float]]:
        """O(N log N) pgvector HNSW lateral lookup for very large graphs (>1,600 nodes)."""
        k_per = max(1, min(12, int(per_node) * 2)) if (per_node is not None and int(per_node) > 0) else 6
        k_lat = max(9, min(24, k_per + 4))
        with conn.transaction():
            with conn.cursor() as cur:
                cur.execute("SET LOCAL enable_seqscan = off")
                cur.execute("SET LOCAL hnsw.ef_search = 32")
                cur.execute(
                    """
                    WITH sel AS (
                        SELECT id, vector
                        FROM public.memories
                        WHERE id = ANY(%s::uuid[]) AND vector IS NOT NULL
                    ),
                    raw_nn AS (
                        SELECT
                            LEAST(a.id, b.id) AS u,
                            GREATEST(a.id, b.id) AS v,
                            (1.0 - (a.vector <=> b.vector))::float8 AS sim
                        FROM sel a
                        CROSS JOIN LATERAL (
                            SELECT m.id, m.vector
                            FROM public.memories m
                            ORDER BY m.vector <=> a.vector ASC
                            LIMIT %s
                        ) b
                        WHERE b.id <> a.id
                          AND b.id = ANY(%s::uuid[])
                          AND (1.0 - (a.vector <=> b.vector)) >= %s
                    ),
                    dedup AS (
                        SELECT u, v, MAX(sim)::float8 AS sim
                        FROM raw_nn
                        GROUP BY u, v
                    ),
                    ranked AS (
                        SELECT u, v, sim,
                               ROW_NUMBER() OVER (PARTITION BY u ORDER BY sim DESC, v) AS ru,
                               ROW_NUMBER() OVER (PARTITION BY v ORDER BY sim DESC, u) AS rv
                        FROM dedup
                    )
                    SELECT u::text, v::text, sim
                    FROM ranked
                    WHERE ru <= %s OR rv <= %s
                    ORDER BY LEAST(ru, rv) ASC, sim DESC
                    LIMIT %s
                    """,
                    (list(uuid_ids), k_lat, list(uuid_ids), float(threshold), k_per, k_per, int(limit)),
                )
                rows = cur.fetchall()
        out = [(str(r[0]), str(r[1]), float(r[2])) for r in rows]
        out.sort(key=lambda item: item[2], reverse=True)
        return out

    def similar_memory_pairs(
        self,
        ids: Sequence[str],
        *,
        threshold: float = 0.64,
        limit: int = 2400,
        per_node: Optional[int] = None,
    ) -> Optional[List[Tuple[str, str, float]]]:
        """Return top embedding-similar memory pairs restricted to ``ids``.

        Uses BLAS matrix cosine similarity for graphs up to 1,600 nodes (exact
        within the selected subset, ~0.5s at 1,200 nodes), pgvector HNSW
        lateral lookup for larger graphs, and exact SQL join as fallback.
        Returns ``None`` when unavailable so callers fall back lexically.
        """
        if not self.is_postgres or not ids:
            return None
        uuid_ids = []
        for raw in ids:
            try:
                uuid.UUID(str(raw))
                uuid_ids.append(str(raw))
            except ValueError:
                continue
        if len(uuid_ids) < 2:
            return []
        try:
            with self._pg.connection() as conn:
                if len(uuid_ids) <= 1600:
                    with conn.cursor() as cur:
                        fast = self._similar_pairs_numpy(
                            cur,
                            uuid_ids,
                            threshold=float(threshold),
                            limit=int(limit),
                            per_node=per_node,
                        )
                    if fast is not None:
                        return fast
                if len(uuid_ids) > 450:
                    try:
                        return self._similar_pairs_hnsw(
                            conn,
                            uuid_ids,
                            threshold=float(threshold),
                            limit=int(limit),
                            per_node=per_node,
                        )
                    except Exception as exc:  # pragma: no cover - depends on HNSW index
                        LOG.warning("HNSW lateral similar_memory_pairs fallback: %s", str(exc)[:180])
                with conn.cursor() as cur:
                    if per_node is not None and int(per_node) > 0:
                        k_per = max(1, min(12, int(per_node) * 2))
                        cur.execute(
                            """
                            WITH sel AS (
                                SELECT id, vector
                                FROM public.memories
                                WHERE id = ANY(%s::uuid[]) AND vector IS NOT NULL
                            ),
                            raw_pairs AS (
                                SELECT a.id AS u, b.id AS v,
                                       (1.0 - (a.vector <=> b.vector))::float8 AS sim
                                FROM sel a
                                JOIN sel b ON a.id < b.id
                                WHERE (1.0 - (a.vector <=> b.vector)) >= %s
                            ),
                            directed AS (
                                SELECT u AS node_id, u, v, sim FROM raw_pairs
                                UNION ALL
                                SELECT v AS node_id, u, v, sim FROM raw_pairs
                            ),
                            ranked AS (
                                SELECT u, v, sim,
                                       ROW_NUMBER() OVER (
                                           PARTITION BY node_id
                                           ORDER BY sim DESC
                                       ) AS rn
                                FROM directed
                            )
                            SELECT u::text, v::text, MAX(sim)::float8 AS sim
                            FROM ranked
                            WHERE rn <= %s
                            GROUP BY u, v
                            ORDER BY sim DESC
                            LIMIT %s
                            """,
                            (uuid_ids, float(threshold), k_per, int(limit)),
                        )
                    else:
                        cur.execute(
                            """
                            WITH sel AS (
                                SELECT id, vector
                                FROM public.memories
                                WHERE id = ANY(%s::uuid[]) AND vector IS NOT NULL
                            )
                            SELECT a.id::text, b.id::text,
                                   (1.0 - (a.vector <=> b.vector))::float8 AS sim
                            FROM sel a
                            JOIN sel b ON a.id < b.id
                            WHERE (1.0 - (a.vector <=> b.vector)) >= %s
                            ORDER BY sim DESC
                            LIMIT %s
                            """,
                            (uuid_ids, float(threshold), int(limit)),
                        )
                    rows = cur.fetchall()
            return [(str(r[0]), str(r[1]), float(r[2])) for r in rows]
        except Exception as exc:  # pragma: no cover - requires DB + pgvector
            LOG.warning("similar_memory_pairs failed: %s", str(exc)[:200])
            return None

    def close(self) -> None:
        if self._pg is not None:
            self._pg.close()
        if self._sqlite is not None:
            try:
                self._sqlite.close()
            except Exception:
                pass


class EmbedderError(RuntimeError):
    pass


class EmbedderClient:
    """OpenAI-compatible embeddings client for the local Qwen3 endpoint."""

    def __init__(
        self,
        url: str = config.EMBED_URL,
        model: str = config.EMBED_MODEL,
        dims: int = config.EMBED_DIMS,
        timeout: float = config.EMBED_TIMEOUT,
        api_key: str = config.EMBED_API_KEY,
    ):
        self.url = (url or "").strip()
        self.model = model
        self.dims = dims
        self.timeout = timeout
        self.api_key = api_key
        self._client: Optional[httpx.Client] = None
        self._lock = threading.Lock()

    @property
    def configured(self) -> bool:
        return bool(self.url)

    def _endpoint(self) -> str:
        url = self.url.rstrip("/")
        if url.endswith("/embeddings"):
            return url
        if url.endswith("/v1"):
            return url + "/embeddings"
        return url + "/v1/embeddings"

    def _get_client(self) -> httpx.Client:
        with self._lock:
            if self._client is None:
                self._client = httpx.Client(timeout=httpx.Timeout(self.timeout, connect=5.0))
            return self._client

    def embed_texts(self, texts: Sequence[str]) -> List[List[float]]:
        if not self.configured:
            raise EmbedderError("MEM0_EMBED_URL is not configured")
        clean = [str(t or "") for t in texts]
        if not clean:
            return []
        out: List[List[float]] = []
        headers = {"Content-Type": "application/json"}
        if self.api_key:
            headers["Authorization"] = f"Bearer {self.api_key}"
        client = self._get_client()
        endpoint = self._endpoint()
        batch_size = max(1, config.DOC_EMBED_BATCH)
        for start in range(0, len(clean), batch_size):
            batch = clean[start : start + batch_size]
            try:
                resp = client.post(
                    endpoint,
                    json={"model": self.model, "input": batch},
                    headers=headers,
                )
            except httpx.HTTPError as exc:
                raise EmbedderError(f"embedding endpoint unreachable: {type(exc).__name__}") from exc
            if resp.status_code >= 400:
                detail = (resp.text or "")[:180].replace("\n", " ")
                raise EmbedderError(f"embedding endpoint HTTP {resp.status_code}: {detail}")
            try:
                data = resp.json()
            except ValueError as exc:
                raise EmbedderError("embedding endpoint returned non-JSON") from exc
            items = data.get("data") if isinstance(data, dict) else None
            if not isinstance(items, list) or len(items) != len(batch):
                raise EmbedderError("embedding endpoint returned an unexpected result count")
            items = sorted(items, key=lambda it: int(it.get("index", 0)) if isinstance(it, dict) else 0)
            for item in items:
                vec = item.get("embedding") if isinstance(item, dict) else None
                if not isinstance(vec, list) or not vec:
                    raise EmbedderError("embedding endpoint returned an invalid vector")
                try:
                    nums = [float(x) for x in vec]
                except (TypeError, ValueError) as exc:
                    raise EmbedderError("embedding vector contains non-numeric values") from exc
                if len(nums) < self.dims:
                    raise EmbedderError(
                        f"embedding dimension mismatch: expected {self.dims}, got {len(nums)}"
                    )
                if len(nums) > self.dims:
                    # Matryoshka (MRL) models allow a normalized prefix; this
                    # keeps the gateway compatible with 1024-dim endpoints.
                    nums = nums[: self.dims]
                norm = sum(x * x for x in nums) ** 0.5
                if norm > 1e-12:
                    nums = [x / norm for x in nums]
                out.append(nums)
        return out

    def embed_query(self, text: str) -> List[float]:
        vectors = self.embed_texts([text])
        if not vectors:
            raise EmbedderError("empty embedding response")
        return vectors[0]

    def health(self) -> Dict[str, Any]:
        return {
            "configured": self.configured,
            "model": self.model,
            "dims": self.dims,
        }
