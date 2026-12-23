"""Documents + chunks (SuperRAG-lite) for the Mem0 gateway.

Documents live in gateway-owned extension tables and reuse the local Qwen3
embedding endpoint, so they never touch the 1000-memory upstream table or the
Gemini quota.  PostgreSQL uses pgvector + tsvector; SQLite provides a local
development fallback with cosine similarity in Python.
"""
from __future__ import annotations

import json
import logging
import math
import re
from datetime import datetime, timezone
from pathlib import PurePosixPath
from typing import Any, Dict, Iterable, List, Optional, Sequence, Tuple

from . import config
from .chunker import chunk_text
from .storage import EmbedderClient, EmbedderError, ExtensionStore, jdump, jload, new_id, now_iso

LOG = logging.getLogger("mem0_ext.documents")
_DOC_ID_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.:-]{0,79}$")
_WORD_RE = re.compile(r"[\w\u00C0-\u024F-]{2,}", re.UNICODE)


class DocumentError(Exception):
    def __init__(self, message: str, status_code: int = 400):
        super().__init__(message)
        self.message = message
        self.status_code = status_code


def _as_float_list(value: Any) -> List[float]:
    if value is None:
        return []
    if isinstance(value, list):
        return [float(x) for x in value]
    if isinstance(value, tuple):
        return [float(x) for x in value]
    if isinstance(value, (bytes, bytearray)):
        value = value.decode("utf-8", errors="replace")
    if isinstance(value, str):
        raw = value.strip()
        if not raw:
            return []
        if raw.startswith("["):
            try:
                parsed = json.loads(raw)
                if isinstance(parsed, list):
                    return [float(x) for x in parsed]
            except Exception:
                raw = raw.strip("[]")
                return [float(x) for x in raw.split(",") if x.strip()]
        return [float(x) for x in raw.strip("[]").split(",") if x.strip()]
    try:
        return [float(x) for x in value]
    except Exception:
        return []


def _vec_literal(vec: Sequence[float]) -> str:
    return "[" + ",".join(f"{float(x):.7f}" for x in vec) + "]"


def _cosine(a: Sequence[float], b: Sequence[float]) -> float:
    if not a or not b or len(a) != len(b):
        return 0.0
    dot = sum(x * y for x, y in zip(a, b))
    na = sum(x * x for x in a) ** 0.5
    nb = sum(y * y for y in b) ** 0.5
    if na <= 1e-12 or nb <= 1e-12:
        return 0.0
    return dot / (na * nb)


def _tokens(text: str) -> List[str]:
    return [m.group(0).lower() for m in _WORD_RE.finditer(text or "")]


class DocumentService:
    def __init__(self, store: ExtensionStore, embedder: EmbedderClient):
        self.store = store
        self.embedder = embedder

    # ------------------------------------------------------------------ utils
    def _scope_where(
        self,
        user_id: Optional[str],
        app_id: Optional[str],
        doc_ids: Optional[Sequence[str]] = None,
        alias: str = "d",
    ) -> Tuple[str, List[Any]]:
        clauses: List[str] = []
        params: List[Any] = []
        if user_id:
            clauses.append(f"{alias}.user_id = ?")
            params.append(str(user_id))
        if app_id:
            clauses.append(f"{alias}.app_id = ?")
            params.append(str(app_id))
        if doc_ids:
            marks = ",".join("?" for _ in doc_ids)
            clauses.append(f"{alias}.doc_id IN ({marks})")
            params.extend(str(x) for x in doc_ids)
        return (" AND ".join(clauses) if clauses else "1=1"), params

    def _embedding_expr(self) -> str:
        # Only PostgreSQL vector columns need an explicit cast from the text
        # representation produced by psycopg.
        if self.store.is_postgres and self.store.embedding_sql_type.startswith("vector"):
            return "%s::vector"
        return "?"

    # -------------------------------------------------------------- ingestion
    def create_document(
        self,
        body: Dict[str, Any],
        *,
        fixed_user_id: Optional[str] = None,
        fixed_app_id: Optional[str] = None,
    ) -> Dict[str, Any]:
        if not isinstance(body, dict):
            raise DocumentError("JSON object body required", 400)
        content = body.get("content")
        if content is None and isinstance(body.get("content_base64"), str):
            import base64

            try:
                content = base64.b64decode(body["content_base64"], validate=True).decode(
                    "utf-8", errors="strict"
                )
            except Exception:
                raise DocumentError("content_base64 is not valid UTF-8 base64", 400)
        if not isinstance(content, str) or not content.strip():
            raise DocumentError("content is required and must be non-empty text", 400)
        if len(content) > config.DOC_MAX_CHARS:
            raise DocumentError(
                f"content is too large ({len(content)} chars, max {config.DOC_MAX_CHARS})", 413
            )
        title = str(body.get("title") or "").strip()
        if not title:
            first = next((ln.strip("# ").strip() for ln in content.splitlines() if ln.strip()), "Untitled")
            title = first[:120] or "Untitled"
        if len(title) > 200:
            title = title[:200]
        source = str(body.get("source") or "inline").strip()[:500] or "inline"
        mime_type = str(body.get("mime_type") or body.get("content_type") or "").strip()[:120]
        metadata = body.get("metadata") if isinstance(body.get("metadata"), dict) else {}
        metadata = dict(metadata)
        user_id = fixed_user_id or str(body.get("user_id") or config.DEFAULT_USER_ID).strip()
        app_id = fixed_app_id or str(body.get("app_id") or config.DEFAULT_APP_ID).strip()
        if not user_id or not app_id:
            raise DocumentError("user_id and app_id must be non-empty", 400)
        doc_id = str(body.get("doc_id") or "").strip()
        if doc_id:
            if not _DOC_ID_RE.match(doc_id):
                raise DocumentError("doc_id contains invalid characters", 400)
            existing = self.store.query_one(
                "SELECT doc_id, user_id, app_id, created_at FROM {p}documents WHERE doc_id = ?", (doc_id,)
            )
            if existing and (
                existing.get("user_id") != user_id or existing.get("app_id") != app_id
            ):
                raise DocumentError("doc_id already exists in another scope", 403)
        else:
            doc_id = f"doc_{new_id('d')[-16:]}"

        max_chars = body.get("chunk_size") or body.get("max_chars")
        try:
            max_chars_val = int(max_chars) if max_chars is not None else config.DOC_CHUNK_SIZE
        except (TypeError, ValueError):
            raise DocumentError("chunk_size must be an integer", 400)
        if max_chars_val < 200 or max_chars_val > 8000:
            raise DocumentError("chunk_size must be between 200 and 8000", 400)
        overlap = body.get("overlap", body.get("chunk_overlap"))
        try:
            overlap_val = int(overlap) if overlap is not None else config.DOC_CHUNK_OVERLAP
        except (TypeError, ValueError):
            raise DocumentError("overlap must be an integer", 400)
        if overlap_val < 0 or overlap_val > max_chars_val // 2:
            raise DocumentError("overlap must be between 0 and chunk_size/2", 400)

        chunks, detected_type = chunk_text(
            content,
            mime_type=mime_type,
            title=title,
            source=source,
            max_chars=max_chars_val,
            overlap=overlap_val,
        )
        if not chunks:
            raise DocumentError("no text chunks could be produced", 400)

        embeddings: List[Optional[List[float]]] = [None] * len(chunks)
        warning: Optional[str] = None
        if self.embedder.configured:
            try:
                vectors = self.embedder.embed_texts([c.content for c in chunks])
                if len(vectors) != len(chunks):
                    raise EmbedderError("embedding count mismatch")
                embeddings = list(vectors)
            except EmbedderError as exc:
                warning = str(exc)[:240]
                LOG.warning("document %s stored without vectors: %s", doc_id, warning)
        else:
            warning = "MEM0_EMBED_URL is not configured; stored lexical-only"
        embedded_count = sum(1 for vec in embeddings if vec)
        status = "ready" if embedded_count == len(chunks) else (
            "ready_lexical" if embedded_count == 0 else "partial"
        )

        created_at = (
            existing.get("created_at")
            if doc_id and "existing" in locals() and existing
            else now_iso()
        )
        updated_at = now_iso()
        meta_json = jdump(metadata)
        doc_exists = self.store.query_one(
            "SELECT doc_id FROM {p}documents WHERE doc_id = ?", (doc_id,)
        )
        embedding_ph = self._embedding_expr() if self.store.is_postgres and self.store.embedding_sql_type.startswith("vector") else "?"
        # For non-vector Postgres or SQLite use plain placeholder.
        if not self.store.is_postgres or not self.store.embedding_sql_type.startswith("vector"):
            chunk_sql = (
                "INSERT INTO {p}document_chunks "
                "(id, doc_id, chunk_index, content, embedding, metadata, created_at) "
                "VALUES (?, ?, ?, ?, ?, ?, ?)"
            )
        else:
            chunk_sql = (
                "INSERT INTO {p}document_chunks "
                "(id, doc_id, chunk_index, content, embedding, metadata, created_at) "
                "VALUES (?, ?, ?, ?, %s::vector, ?, ?)".replace("%s", "?", 1)
            )
            # All placeholders become %s on Postgres; the explicit cast above
            # is already in the SQL text, so only the fifth value is a vector.
            chunk_sql = (
                "INSERT INTO {p}document_chunks "
                "(id, doc_id, chunk_index, content, embedding, metadata, created_at) "
                "VALUES (?, ?, ?, ?, ?::vector, ?, ?)"
            )
        try:
            if doc_exists:
                self.store.execute("DELETE FROM {p}document_chunks WHERE doc_id = ?", (doc_id,))
                self.store.execute(
                    "UPDATE {p}documents SET user_id=?, app_id=?, title=?, source=?, mime_type=?, "
                    "metadata=?, status=?, chunk_count=?, updated_at=? WHERE doc_id=?",
                    (user_id, app_id, title, source, mime_type, meta_json, status, len(chunks), updated_at, doc_id),
                )
            else:
                created_at = now_iso()
                self.store.execute(
                    "INSERT INTO {p}documents (doc_id, user_id, app_id, title, source, mime_type, "
                    "metadata, status, chunk_count, created_at, updated_at) "
                    "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    (doc_id, user_id, app_id, title, source, mime_type, meta_json, status, len(chunks), created_at, updated_at),
                )
            rows: List[Tuple[Any, ...]] = []
            now = now_iso()
            for idx, chunk in enumerate(chunks):
                vec = embeddings[idx] if idx < len(embeddings) else None
                val = _vec_literal(vec) if (vec and self.store.is_postgres and self.store.embedding_sql_type.startswith("vector")) else (jdump(vec) if vec else None)
                meta = {"type": detected_type, "title": title}
                meta.update(chunk.metadata or {})
                rows.append(
                    (
                        new_id("chk"),
                        doc_id,
                        chunk.index,
                        chunk.content,
                        val,
                        jdump(meta),
                        now,
                    )
                )
            self.store.executemany(chunk_sql, rows)
        except Exception:
            # Clean up a half-written document if possible; re-raise.
            try:
                if not doc_exists:
                    self.store.execute("DELETE FROM {p}document_chunks WHERE doc_id = ?", (doc_id,))
                    self.store.execute("DELETE FROM {p}documents WHERE doc_id = ?", (doc_id,))
            except Exception:
                pass
            raise

        out: Dict[str, Any] = {
            "doc_id": doc_id,
            "id": doc_id,
            "status": status,
            "title": title,
            "source": source,
            "mime_type": mime_type,
            "detected_type": detected_type,
            "user_id": user_id,
            "app_id": app_id,
            "chunk_count": len(chunks),
            "embedded_chunks": embedded_count,
            "created_at": created_at,
            "updated_at": updated_at,
            "metadata": metadata,
            "upserted": bool(doc_exists),
        }
        if warning:
            out["warning"] = warning
        return out

    # ------------------------------------------------------------------ reads
    def list_documents(
        self,
        *,
        user_id: Optional[str] = None,
        app_id: Optional[str] = None,
        page: int = 1,
        page_size: int = 50,
        query: str = "",
    ) -> Dict[str, Any]:
        page = max(1, int(page or 1))
        page_size = max(1, min(100, int(page_size or 50)))
        where, params = self._scope_where(user_id, app_id, alias="d")
        if query.strip():
            where += " AND (LOWER(d.title) LIKE ? OR LOWER(COALESCE(d.source,'')) LIKE ?)"
            like = f"%{query.strip().lower()}%"
            params.extend([like, like])
        count_row = self.store.query_one(
            f"SELECT COUNT(*) AS n FROM {{p}}documents d WHERE {where}", tuple(params)
        )
        total = int((count_row or {}).get("n") or 0)
        offset = (page - 1) * page_size
        rows = self.store.query(
            "SELECT d.doc_id, d.user_id, d.app_id, d.title, d.source, d.mime_type, d.metadata, "
            f"d.status, d.chunk_count, d.created_at, d.updated_at FROM {{p}}documents d "
            f"WHERE {where} ORDER BY d.updated_at DESC, d.doc_id ASC LIMIT ? OFFSET ?",
            tuple(params) + (page_size, offset),
        )
        results = []
        for row in rows:
            item = dict(row)
            item["metadata"] = jload(item.get("metadata"), {}) or {}
            item["id"] = item["doc_id"]
            results.append(item)
        return {
            "count": len(results),
            "total": total,
            "page": page,
            "page_size": page_size,
            "next": page + 1 if page * page_size < total else None,
            "previous": page - 1 if page > 1 else None,
            "results": results,
        }

    def get_document(
        self,
        doc_id: str,
        *,
        user_id: Optional[str] = None,
        app_id: Optional[str] = None,
        include_chunks: bool = True,
    ) -> Optional[Dict[str, Any]]:
        where, params = self._scope_where(user_id, app_id, alias="d")
        row = self.store.query_one(
            "SELECT d.doc_id, d.user_id, d.app_id, d.title, d.source, d.mime_type, d.metadata, "
            f"d.status, d.chunk_count, d.created_at, d.updated_at FROM {{p}}documents d "
            f"WHERE d.doc_id = ? AND {where}",
            (doc_id, *params),
        )
        if not row:
            return None
        item = dict(row)
        item["metadata"] = jload(item.get("metadata"), {}) or {}
        item["id"] = item["doc_id"]
        if include_chunks:
            chunks = self.store.query(
                "SELECT id, chunk_index, content, metadata, created_at FROM {p}document_chunks "
                "WHERE doc_id = ? ORDER BY chunk_index ASC",
                (doc_id,),
            )
            for ch in chunks:
                ch["metadata"] = jload(ch.get("metadata"), {}) or {}
            item["chunks"] = chunks
        return item

    def delete_document(
        self,
        doc_id: str,
        *,
        user_id: Optional[str] = None,
        app_id: Optional[str] = None,
    ) -> bool:
        doc = self.get_document(doc_id, user_id=user_id, app_id=app_id, include_chunks=False)
        if not doc:
            return False
        self.store.execute("DELETE FROM {p}document_chunks WHERE doc_id = ?", (doc_id,))
        self.store.execute("DELETE FROM {p}documents WHERE doc_id = ?", (doc_id,))
        return True

    def stats(
        self, *, user_id: Optional[str] = None, app_id: Optional[str] = None
    ) -> Dict[str, Any]:
        where, params = self._scope_where(user_id, app_id, alias="d")
        row = self.store.query_one(
            "SELECT COUNT(*) AS docs, COALESCE(SUM(d.chunk_count),0) AS chunks "
            f"FROM {{p}}documents d WHERE {where}",
            tuple(params),
        ) or {}
        return {
            "documents": int(row.get("docs") or 0),
            "chunks": int(row.get("chunks") or 0),
            "embedder": self.embedder.health(),
        }

    # ----------------------------------------------------------------- search
    def search_chunks(
        self,
        query: str,
        *,
        user_id: Optional[str] = None,
        app_id: Optional[str] = None,
        doc_ids: Optional[Sequence[str]] = None,
        top_k: int = 10,
        threshold: Optional[float] = None,
    ) -> Dict[str, Any]:
        query = (query or "").strip()
        if not query:
            return {"results": [], "warning": None}
        top_k = max(1, min(100, int(top_k or 10)))
        warning: Optional[str] = None
        qvec: Optional[List[float]] = None
        if self.embedder.configured:
            try:
                qvec = self.embedder.embed_query(query)
            except EmbedderError as exc:
                warning = str(exc)[:200]
                LOG.warning("chunk vector search failed, using lexical fallback: %s", warning)
        else:
            warning = "embedding not configured; lexical search only"

        use_pg_vector = (
            self.store.is_postgres
            and self.store.embedding_sql_type.startswith("vector")
        )
        if use_pg_vector:
            results = self._search_pg_vector(
                query,
                qvec,
                user_id=user_id,
                app_id=app_id,
                doc_ids=doc_ids,
                top_k=top_k,
                threshold=threshold,
            )
        else:
            results = self._search_python(
                query,
                qvec,
                user_id=user_id,
                app_id=app_id,
                doc_ids=doc_ids,
                top_k=top_k,
                threshold=threshold,
            )
        out: Dict[str, Any] = {"results": results}
        if warning:
            out["warning"] = warning
        return out

    def _result_item(
        self,
        row: Dict[str, Any],
        score: float,
        *,
        cosine: Optional[float] = None,
        lexical: Optional[float] = None,
    ) -> Dict[str, Any]:
        return {
            "type": "chunk",
            "id": row.get("id"),
            "chunk": row.get("content"),
            "content": row.get("content"),
            "score": round(float(score), 6),
            "chunk_index": int(row.get("chunk_index") or 0),
            "doc_id": row.get("doc_id"),
            "document": {
                "doc_id": row.get("doc_id"),
                "id": row.get("doc_id"),
                "title": row.get("title") or "Untitled",
                "source": row.get("source"),
                "mime_type": row.get("mime_type"),
                "user_id": row.get("user_id"),
                "app_id": row.get("app_id"),
                "metadata": jload(row.get("doc_metadata"), {}) or {},
            },
            "metadata": jload(row.get("metadata"), {}) or {},
            "created_at": row.get("created_at"),
            "score_details": {
                "cosine": round(float(cosine), 6) if cosine is not None else None,
                "lexical": round(float(lexical), 6) if lexical is not None else None,
            },
        }

    def _search_pg_vector(
        self,
        query: str,
        qvec: Optional[List[float]],
        *,
        user_id: Optional[str],
        app_id: Optional[str],
        doc_ids: Optional[Sequence[str]],
        top_k: int,
        threshold: Optional[float],
    ) -> List[Dict[str, Any]]:
        where, params = self._scope_where(user_id, app_id, doc_ids, alias="d")
        base_select = (
            "SELECT c.id, c.doc_id, c.chunk_index, c.content, c.metadata, c.created_at, "
            "d.title, d.source, d.mime_type, d.user_id, d.app_id, d.metadata AS doc_metadata "
            "FROM {p}document_chunks c JOIN {p}documents d ON d.doc_id = c.doc_id "
        )
        candidates: Dict[str, Dict[str, Any]] = {}
        max_lex = 0.0
        if qvec is not None:
            vec_lit = _vec_literal(qvec)
            k = config.DOC_SEARCH_VECTOR_K
            rows = self.store.query(
                base_select
                + f"WHERE c.embedding IS NOT NULL AND {where} "
                + "ORDER BY c.embedding <=> ?::vector LIMIT ?",
                (*params, vec_lit, k),
            )
            # Fetch cosine in a second lightweight query to keep SQL order
            # simple and ensure the distance expression is available.
            if rows:
                ids = [r["id"] for r in rows]
                marks = ",".join("?" for _ in ids)
                scored = self.store.query(
                    f"SELECT id, 1 - (embedding <=> ?::vector) AS cosine "
                    f"FROM {{p}}document_chunks WHERE id IN ({marks})",
                    (vec_lit, *ids),
                )
                cmap = {r["id"]: float(r.get("cosine") or 0.0) for r in scored}
                for row in rows:
                    row["cosine"] = cmap.get(row["id"], 0.0)
                    candidates[row["id"]] = row
        lex_k = config.DOC_SEARCH_LEXICAL_K
        lex_rows = self.store.query(
            base_select
            + f"WHERE to_tsvector('simple', c.content) @@ plainto_tsquery('simple', ?) AND {where} "
            + "ORDER BY ts_rank_cd(to_tsvector('simple', c.content), plainto_tsquery('simple', ?)) DESC "
            + "LIMIT ?",
            (query, *params, query, lex_k),
        )
        if lex_rows:
            ids = [r["id"] for r in lex_rows]
            marks = ",".join("?" for _ in ids)
            ranks = self.store.query(
                f"SELECT id, ts_rank_cd(to_tsvector('simple', content), plainto_tsquery('simple', ?)) AS lex "
                f"FROM {{p}}document_chunks WHERE id IN ({marks})",
                (query, *ids),
            )
            rmap = {r["id"]: float(r.get("lex") or 0.0) for r in ranks}
            max_lex = max([0.0, *rmap.values()])
            for row in lex_rows:
                lex_val = rmap.get(row["id"], 0.0)
                if row["id"] in candidates:
                    candidates[row["id"]]["lex"] = lex_val
                else:
                    row["lex"] = lex_val
                    candidates[row["id"]] = row

        default_threshold = 0.1 if qvec is not None else 0.01
        min_score = default_threshold if threshold is None else max(0.0, min(1.0, float(threshold)))
        results: List[Dict[str, Any]] = []
        for row in candidates.values():
            cos = float(row.get("cosine") or 0.0) if qvec is not None else 0.0
            lex = float(row.get("lex") or 0.0)
            lex_norm = (lex / max_lex) if max_lex > 0 else 0.0
            score = (0.75 * max(0.0, cos) if qvec is not None else 0.0) + (0.25 * lex_norm if lex > 0 else 0.0)
            if score < min_score or score <= 0.0:
                continue
            results.append(
                self._result_item(row, score, cosine=cos if qvec is not None else None, lexical=lex if lex > 0 else None)
            )
        results.sort(key=lambda r: (r["score"], r["id"]), reverse=True)
        return results[:top_k]

    def _search_python(
        self,
        query: str,
        qvec: Optional[List[float]],
        *,
        user_id: Optional[str],
        app_id: Optional[str],
        doc_ids: Optional[Sequence[str]],
        top_k: int,
        threshold: Optional[float],
    ) -> List[Dict[str, Any]]:
        where, params = self._scope_where(user_id, app_id, doc_ids, alias="d")
        rows = self.store.query(
            "SELECT c.id, c.doc_id, c.chunk_index, c.content, c.embedding, c.metadata, c.created_at, "
            "d.title, d.source, d.mime_type, d.user_id, d.app_id, d.metadata AS doc_metadata "
            "FROM {p}document_chunks c JOIN {p}documents d ON d.doc_id = c.doc_id "
            f"WHERE {where}",
            tuple(params),
        )
        q_tokens = _tokens(query)
        scored: List[Tuple[float, float, float, Dict[str, Any]]] = []
        for row in rows:
            cos = 0.0
            if qvec is not None and row.get("embedding") is not None:
                vec = _as_float_list(row.get("embedding"))
                if len(vec) == len(qvec):
                    cos = max(0.0, _cosine(qvec, vec))
            lex_raw = 0.0
            if q_tokens:
                text = (row.get("content") or "").lower()
                if text:
                    hits = 0
                    for term in set(q_tokens):
                        hits += text.count(term)
                    lex_raw = hits / (len(text) ** 0.5 + 1.0)
            scored.append((cos, lex_raw, 0.0, row))
        max_lex = max([item[1] for item in scored], default=0.0)
        default_threshold = 0.1 if qvec is not None else 0.01
        min_score = default_threshold if threshold is None else max(0.0, min(1.0, float(threshold)))
        results: List[Dict[str, Any]] = []
        for cos, lex_raw, _unused, row in scored:
            lex_norm = (lex_raw / max_lex) if max_lex > 0 else 0.0
            score = (0.75 * cos if qvec is not None else 0.0) + (0.25 * lex_norm if lex_raw > 0 else 0.0)
            if score < min_score or score <= 0.0:
                continue
            results.append(
                self._result_item(
                    row, score, cosine=cos if qvec is not None else None, lexical=lex_norm if lex_raw > 0 else None
                )
            )
        results.sort(key=lambda r: (r["score"], r["id"]), reverse=True)
        return results[:top_k]
