"""Memory intelligence services: context, profile, relations, review, forgetting."""
from __future__ import annotations

import json
import logging
import math
import re
import threading
import uuid
from collections import Counter, defaultdict
from datetime import datetime, timedelta, timezone
from typing import Any, Callable, Dict, Iterable, List, Optional, Sequence, Set, Tuple
from urllib.parse import quote

from . import config
from .storage import ExtensionStore, jdump, jload, new_id, now_iso

LOG = logging.getLogger("mem0_ext.intelligence")

_WORD_RE = re.compile(r"[\w\u00C0-\u024F-]{2,}", re.UNICODE)
_PREFERENCE_RE = re.compile(
    r"\b(?:prefer(?:s|red)?|wants?|always|never|uses?|standard|conventions?|"
    r"selalu|memilih|suka|jangan|kebiasaan|aturan|pakai|lebih suka|utamakan)\b",
    re.IGNORECASE,
)
_REPLACEMENT_RE = re.compile(
    r"\b(?:now|switched|switch(?:ed)? to|instead|no longer|changed to|moved to|"
    r"replaced|deprecated|sekarang|ganti|diganti|tidak lagi|beralih|pindah ke|"
    r"mulai sekarang|lebih baik pakai)\b",
    re.IGNORECASE,
)
_DYNAMIC_KINDS = {"session_summary", "error_resolution", "implementation", "verification"}
_HIDDEN_RELATIONS = {"updates", "duplicate"}
_RELATION_TYPES = {"updates", "extends", "derives", "duplicate", "linked"}


def _tokens(text: Any) -> List[str]:
    return [m.group(0).lower() for m in _WORD_RE.finditer(str(text or ""))]


def _token_set(text: Any) -> Set[str]:
    return set(_tokens(text))


def token_jaccard(a: Any, b: Any) -> float:
    sa, sb = _token_set(a), _token_set(b)
    if not sa or not sb:
        return 0.0
    return len(sa & sb) / len(sa | sb)


def shingle_jaccard(a: Any, b: Any, n: int = 3) -> float:
    ta, tb = _tokens(a), _tokens(b)
    if not ta or not tb:
        return 0.0
    if len(ta) < n or len(tb) < n:
        return token_jaccard(a, b)
    sa = {tuple(ta[i : i + n]) for i in range(0, len(ta) - n + 1)}
    sb = {tuple(tb[i : i + n]) for i in range(0, len(tb) - n + 1)}
    return len(sa & sb) / len(sa | sb)


def parse_dt(value: Any) -> Optional[datetime]:
    if not value:
        return None
    raw = str(value).strip()
    if not raw:
        return None
    if raw.endswith("Z"):
        raw = raw[:-1] + "+00:00"
    try:
        dt = datetime.fromisoformat(raw)
    except ValueError:
        try:
            dt = datetime.strptime(raw[:10], "%Y-%m-%d")
        except ValueError:
            return None
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=timezone.utc)
    return dt.astimezone(timezone.utc)


def age_days(value: Any) -> Optional[float]:
    dt = parse_dt(value)
    if not dt:
        return None
    return max(0.0, (datetime.now(timezone.utc) - dt).total_seconds() / 86400.0)


def flatten_memory(item: Dict[str, Any]) -> Dict[str, Any]:
    md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
    flat = dict(md)
    for k, v in item.items():
        if k in ("metadata", "score_details"):
            continue
        if v is not None:
            flat[k] = v
    if not flat.get("data") and item.get("memory"):
        flat["data"] = item["memory"]
    return flat


def _memory_text(item: Dict[str, Any]) -> str:
    return str(item.get("memory") or (item.get("metadata") or {}).get("data") or "").strip()


def _memory_scope(item: Dict[str, Any], key: str) -> str:
    val = item.get(key)
    if val:
        return str(val)
    md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
    return str(md.get(key) or "")


def _clip(text: str, limit: int = 360) -> str:
    text = " ".join(str(text or "").split())
    if len(text) <= limit:
        return text
    return text[: max(0, limit - 1)].rstrip() + "…"


# ---------------------------------------------------------------------------
# Context (organisation + scope supporting context)
# ---------------------------------------------------------------------------

class ContextService:
    def __init__(self, store: ExtensionStore):
        self.store = store

    def _row_to_entry(self, row: Optional[Dict[str, Any]]) -> Optional[Dict[str, Any]]:
        if not row:
            return None
        return {
            "text": row.get("text") or "",
            "updated_at": row.get("updated_at"),
        }

    def get_org(self) -> Dict[str, Any]:
        row = self.store.query_one(
            "SELECT text, updated_at FROM {p}context_entries WHERE scope_key = ?", ("org",)
        )
        return self._row_to_entry(row) or {"text": "", "updated_at": None}

    @staticmethod
    def _scope_key(user_id: str, app_id: str) -> str:
        return f"scope:{quote(user_id, safe='')}:{quote(app_id, safe='')}"

    def set_org(self, text: str, *, actor: str = "context") -> Dict[str, Any]:
        value = self._validate(text)
        now = now_iso()
        self.store.execute(
            "INSERT INTO {p}context_entries (scope_key, kind, user_id, app_id, text, updated_at) "
            "VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT(scope_key) DO UPDATE SET text = excluded.text, "
            "updated_at = excluded.updated_at",
            ("org", "org", None, None, value, now),
        )
        audit(self.store, actor, "set_org", "org", {"chars": len(value)})
        return {"text": value, "updated_at": now}

    def set_scope(self, user_id: str, app_id: str, text: str, *, actor: str = "context") -> Dict[str, Any]:
        user_id = str(user_id or "").strip()
        app_id = str(app_id or "").strip()
        if not user_id or not app_id:
            raise ValueError("user_id and app_id are required")
        value = self._validate(text)
        key = self._scope_key(user_id, app_id)
        now = now_iso()
        self.store.execute(
            "INSERT INTO {p}context_entries (scope_key, kind, user_id, app_id, text, updated_at) "
            "VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT(scope_key) DO UPDATE SET text = excluded.text, "
            "updated_at = excluded.updated_at",
            (key, "scope", user_id, app_id, value, now),
        )
        audit(self.store, actor, "set_scope", key, {"chars": len(value)})
        return {"user_id": user_id, "app_id": app_id, "text": value, "updated_at": now}

    def get_scope(self, user_id: str, app_id: str) -> Optional[Dict[str, Any]]:
        row = self.store.query_one(
            "SELECT text, updated_at FROM {p}context_entries WHERE scope_key = ?",
            (self._scope_key(user_id, app_id),),
        )
        return self._row_to_entry(row)

    def delete_scope(self, user_id: str, app_id: str, *, actor: str = "context") -> bool:
        key = self._scope_key(user_id, app_id)
        changed = self.store.execute(
            "DELETE FROM {p}context_entries WHERE scope_key = ?", (key,)
        )
        audit(self.store, actor, "delete_scope", key, {})
        return changed > 0

    def list_all(self) -> Dict[str, Any]:
        rows = self.store.query(
            "SELECT scope_key, kind, user_id, app_id, text, updated_at FROM {p}context_entries "
            "ORDER BY kind, scope_key"
        )
        org = {"text": "", "updated_at": None}
        scopes: List[Dict[str, Any]] = []
        for row in rows:
            entry = {
                "user_id": row.get("user_id"),
                "app_id": row.get("app_id"),
                "text": row.get("text") or "",
                "updated_at": row.get("updated_at"),
            }
            if row.get("kind") == "org":
                org = {"text": entry["text"], "updated_at": entry["updated_at"]}
            else:
                scopes.append(entry)
        return {"org": org, "scopes": scopes, "max_chars": config.CONTEXT_MAX_CHARS}

    def _validate(self, text: Any) -> str:
        if not isinstance(text, str):
            raise ValueError("text must be a string")
        value = text.strip()
        if len(value) > config.CONTEXT_MAX_CHARS:
            raise ValueError(f"text exceeds {config.CONTEXT_MAX_CHARS} characters")
        return value

    def build_prompt(self, base_prompt: Optional[str], user_id: Optional[str], app_id: Optional[str]) -> Optional[str]:
        org = (self.get_org().get("text") or "").strip()
        scope = ""
        if user_id and app_id:
            row = self.get_scope(str(user_id), str(app_id))
            if row:
                scope = (row.get("text") or "").strip()
        base = (base_prompt or "").strip()
        if not org and not scope and not base:
            return None
        parts: List[str] = []
        if org:
            parts.append("## Organizational memory policy\n" + org)
        if scope:
            parts.append("## Project supporting context\n" + scope)
        if base:
            parts.append("## Caller instructions\n" + base)
        merged = "\n\n".join(parts)
        if len(merged) <= config.PROMPT_MAX_CHARS:
            return merged
        # Preserve org + scope; trim caller instructions first, then scope tail
        # only as a last resort. Build head strictly from non-base parts so
        # caller instructions are never duplicated when org is empty.
        head_parts: List[str] = []
        if org:
            head_parts.append("## Organizational memory policy\n" + org)
        if scope:
            head_parts.append("## Project supporting context\n" + scope)
        head = "\n\n".join(head_parts)
        if base:
            room = config.PROMPT_MAX_CHARS - len(head) - (2 if head else 0) - len("## Caller instructions\n")
            if room > 0:
                trimmed = base[:room].rstrip()
                merged = (head + "\n\n" if head else "") + "## Caller instructions\n" + trimmed
                if len(merged) <= config.PROMPT_MAX_CHARS:
                    return merged
        if scope and len(org) + len(scope) + 80 > config.PROMPT_MAX_CHARS:
            room = max(0, config.PROMPT_MAX_CHARS - len(org) - 80)
            scope = scope[:room].rstrip()
            parts = []
            if org:
                parts.append("## Organizational memory policy\n" + org)
            if scope:
                parts.append("## Project supporting context\n" + scope)
            merged = "\n\n".join(parts)
        return merged[: config.PROMPT_MAX_CHARS]


# ---------------------------------------------------------------------------
# Audit
# ---------------------------------------------------------------------------

def audit(store: ExtensionStore, actor: str, action: str, target: str, detail: Any = None) -> None:
    try:
        store.execute(
            "INSERT INTO {p}audit_log (id, actor, action, target, detail, created_at) "
            "VALUES (?, ?, ?, ?, ?, ?)",
            (
                new_id("aud"),
                str(actor or "unknown")[:120],
                str(action)[:80],
                str(target or "")[:200],
                jdump(detail if detail is not None else {}),
                now_iso(),
            ),
        )
    except Exception as exc:  # pragma: no cover - auditing must not break requests
        LOG.warning("audit write failed: %s", str(exc)[:160])


def list_audit(store: ExtensionStore, *, limit: int = 50, offset: int = 0) -> Dict[str, Any]:
    limit = max(1, min(200, int(limit or 50)))
    offset = max(0, int(offset or 0))
    total_row = store.query_one("SELECT COUNT(*) AS n FROM {p}audit_log") or {}
    rows = store.query(
        "SELECT id, actor, action, target, detail, created_at FROM {p}audit_log "
        "ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?",
        (limit, offset),
    )
    for row in rows:
        row["detail"] = jload(row.get("detail"), {}) or {}
    return {
        "count": len(rows),
        "total": int(total_row.get("n") or 0),
        "limit": limit,
        "offset": offset,
        "results": rows,
    }


# ---------------------------------------------------------------------------
# Profile
# ---------------------------------------------------------------------------

def _profile_item(item: Dict[str, Any], bucket: Optional[str] = None, limit: int = 360) -> Dict[str, Any]:
    md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
    out = {
        "id": item.get("id"),
        "memory": _clip(_memory_text(item), limit),
        "kind": md.get("kind") or md.get("type") or "record",
        "app_id": md.get("app_id") or item.get("app_id"),
        "created_at": item.get("created_at"),
        "updated_at": item.get("updated_at") or item.get("created_at"),
    }
    if bucket:
        out["bucket"] = bucket
    return out


def _dedupe_profile(items: List[Dict[str, Any]], threshold: float = 0.78) -> List[Dict[str, Any]]:
    kept: List[Dict[str, Any]] = []
    for item in items:
        text = item.get("memory") or ""
        if any(shingle_jaccard(text, k.get("memory") or "") >= threshold for k in kept):
            continue
        kept.append(item)
    return kept


def build_profile(
    items: Sequence[Dict[str, Any]],
    hidden_ids: Set[str],
    *,
    user_id: str,
    app_id: Optional[str] = None,
    buckets: Optional[Sequence[str]] = None,
    limit: int = 12,
    days: int = 14,
) -> Dict[str, Any]:
    limit = max(1, min(50, int(limit or 12)))
    days = max(1, min(365, int(days or 14)))
    now = datetime.now(timezone.utc)
    scoped: List[Dict[str, Any]] = []
    for item in items:
        mid = str(item.get("id") or "")
        if not mid or mid in hidden_ids:
            continue
        if _memory_scope(item, "user_id") != str(user_id):
            continue
        if app_id and _memory_scope(item, "app_id") != str(app_id):
            continue
        text = _memory_text(item)
        if not text:
            continue
        md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
        if str(md.get("review_status") or "").lower() == "declined":
            continue
        exp = parse_dt(md.get("expiration_date") or item.get("expiration_date"))
        if exp and exp <= now:
            continue
        scoped.append(item)

    static_ranked: List[Tuple[float, str, Dict[str, Any]]] = []
    dynamic_ranked: List[Tuple[float, Dict[str, Any]]] = []
    for item in scoped:
        md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
        kind = str(md.get("kind") or md.get("type") or "record")
        text = _memory_text(item)
        ts = str(item.get("updated_at") or item.get("created_at") or "")
        age = age_days(ts)
        section = str(md.get("profile_section") or "").strip().lower()
        is_static = (
            section == "static"
            or kind == "decision"
            or (kind == "project_learning" and bool(_PREFERENCE_RE.search(text)))
        )
        if is_static:
            score = 0.0
            if section == "static":
                try:
                    weight = float(md.get("profile_weight") or 0)
                except (TypeError, ValueError):
                    weight = 0.0
                score += 3.0 + weight
            if kind == "decision":
                score += 2.0
            if kind == "project_learning" and _PREFERENCE_RE.search(text):
                score += 1.0
            if age is not None:
                score += 0.6 * math.exp(-age / 45.0)
            static_ranked.append((score, ts, item))
        is_dynamic = section == "dynamic" or kind in _DYNAMIC_KINDS
        if is_dynamic and section != "static":
            if age is None or age <= days or section == "dynamic":
                dyn_score = (0.2 if kind == "session_summary" else 0.0) + (
                    0.5 * math.exp(-(age or 0.0) / max(1.0, float(days)))
                )
                dynamic_ranked.append((dyn_score, item))

    static_ranked.sort(key=lambda it: (it[0], it[1]), reverse=True)
    static_items = _dedupe_profile(
        [_profile_item(it[2], "preferences") for it in static_ranked]
    )[:limit]

    dynamic_ranked.sort(
        key=lambda it: str(it[1].get("updated_at") or it[1].get("created_at") or ""), reverse=True
    )
    static_texts = [s["memory"] for s in static_items]
    dynamic_items: List[Dict[str, Any]] = []
    for _score, item in dynamic_ranked:
        cand = _profile_item(item, "dynamic")
        if any(shingle_jaccard(cand["memory"], s) >= 0.78 for s in static_texts + [d["memory"] for d in dynamic_items]):
            continue
        dynamic_items.append(cand)
        if len(dynamic_items) >= limit:
            break

    requested = list(buckets) if buckets else ["preferences", "projects", "fixes", "sessions"]
    requested = [str(b).strip().lower() for b in requested if str(b).strip()][:12]
    bucket_out: Dict[str, List[Dict[str, Any]]] = {}

    def _recent(kind: str, cap: int) -> List[Dict[str, Any]]:
        rows = [
            it for it in scoped
            if str((it.get("metadata") or {}).get("kind") or "") == kind
            and not (it.get("id") in hidden_ids)
        ]
        rows.sort(key=lambda x: str(x.get("updated_at") or x.get("created_at") or ""), reverse=True)
        return _dedupe_profile([_profile_item(x, kind) for x in rows])[:cap]

    for name in requested:
        if name in ("preferences", "prefs", "static"):
            bucket_out[name] = static_items[: max(6, min(limit, 12))]
        elif name in ("projects", "project"):
            by_app: Dict[str, List[Dict[str, Any]]] = defaultdict(list)
            for item in scoped:
                aid = str(_memory_scope(item, "app_id") or "unknown")
                by_app[aid].append(item)
            entries: List[Dict[str, Any]] = []
            ordered_apps = sorted(
                by_app.items(),
                key=lambda kv: (
                    max(str(x.get("updated_at") or x.get("created_at") or "") for x in kv[1]),
                    len(kv[1]),
                ),
                reverse=True,
            )
            for aid, group in ordered_apps:
                group.sort(
                    key=lambda x: (
                        str((x.get("metadata") or {}).get("kind") or "") == "decision",
                        str((x.get("metadata") or {}).get("kind") or "") == "project_learning",
                        str(x.get("updated_at") or x.get("created_at") or ""),
                    ),
                    reverse=True,
                )
                picked = _dedupe_profile([_profile_item(x, "projects") for x in group])[:2]
                for entry in picked:
                    entry["app_id"] = aid
                    entry["bucket"] = "projects"
                    entries.append(entry)
                if len(entries) >= max(limit, 6):
                    break
            bucket_out[name] = entries[: max(limit, 6)]
        elif name in ("fixes", "fix", "errors"):
            bucket_out[name] = _recent("error_resolution", max(6, min(limit, 10)))
        elif name in ("sessions", "session", "dynamic"):
            bucket_out[name] = _recent("session_summary", max(3, min(limit, 6)))
        else:
            rows = [
                _profile_item(it, name)
                for it in scoped
                if str((it.get("metadata") or {}).get("bucket") or "").lower() == name
            ]
            rows.sort(key=lambda x: str(x.get("updated_at") or ""), reverse=True)
            bucket_out[name] = _dedupe_profile(rows)[:limit]

    headline = static_items[0]["memory"][:160] if static_items else (
        dynamic_items[0]["memory"][:160] if dynamic_items else ""
    )
    return {
        "profile": {
            "static": static_items,
            "dynamic": dynamic_items,
            "buckets": bucket_out,
            "summary": headline,
            "stats": {
                "considered": len(scoped),
                "static": len(static_items),
                "dynamic": len(dynamic_items),
                "buckets": {k: len(v) for k, v in bucket_out.items()},
            },
        },
        "scope": {"user_id": user_id, "app_id": app_id},
        "generated_at": now_iso(),
    }


# ---------------------------------------------------------------------------
# Relations, review queue and semantic forgetting storage
# ---------------------------------------------------------------------------

class RelationService:
    def __init__(self, store: ExtensionStore):
        self.store = store

    def _insert_relation(
        self,
        src_id: str,
        dst_id: str,
        relation: str,
        confidence: float,
        *,
        status: str = "suggested",
        reason: str = "",
        create_review: bool = True,
        old_text: str = "",
        new_text: str = "",
    ) -> Optional[Dict[str, Any]]:
        if not src_id or not dst_id or src_id == dst_id:
            return None
        if relation not in _RELATION_TYPES:
            relation = "linked"
        existing = self.store.query_one(
            "SELECT * FROM {p}relations WHERE src_id = ? AND dst_id = ? AND relation = ?",
            (src_id, dst_id, relation),
        )
        if existing:
            return existing
        rel_id = new_id("rel")
        now = now_iso()
        self.store.execute(
            "INSERT INTO {p}relations (id, src_id, dst_id, relation, confidence, status, reason, created_at, decided_at) "
            "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            (rel_id, src_id, dst_id, relation, round(float(confidence), 4), status, reason[:240], now, None),
        )
        rel = {
            "id": rel_id,
            "src_id": src_id,
            "dst_id": dst_id,
            "relation": relation,
            "confidence": round(float(confidence), 4),
            "status": status,
            "reason": reason[:240],
            "created_at": now,
            "decided_at": None,
        }
        if create_review and relation in _HIDDEN_RELATIONS:
            self._create_review(
                "relation",
                memory_id=dst_id,
                relation_id=rel_id,
                payload={
                    "relation": relation,
                    "new_memory_id": src_id,
                    "old_memory_id": dst_id,
                    "confidence": rel["confidence"],
                    "new_text": _clip(new_text, 240),
                    "old_text": _clip(old_text, 240),
                    "reason": rel["reason"],
                },
            )
        return rel

    def _create_review(
        self, kind: str, *, memory_id: Optional[str] = None, relation_id: Optional[str] = None, payload: Dict[str, Any]
    ) -> str:
        rid = new_id("rev")
        self.store.execute(
            "INSERT INTO {p}review_queue (id, kind, memory_id, relation_id, payload, status, created_at, decided_at) "
            "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            (rid, kind, memory_id, relation_id, jdump(payload), "pending", now_iso(), None),
        )
        return rid

    def classify_and_link(
        self,
        new_items: Sequence[Dict[str, Any]],
        scope: Dict[str, Any],
        linked_map: Optional[Dict[str, List[str]]] = None,
    ) -> Dict[str, Any]:
        """Persist relation suggestions after an add, using only existing data.

        ``new_items`` are serialized memory dicts (id, memory, metadata).  When
        extraction returned ``linked_memory_ids`` those UUIDs are authoritative
        hints; otherwise a cheap token-overlap heuristic proposes relations.
        """
        linked_map = linked_map or {}
        added: List[Dict[str, Any]] = []
        if not new_items:
            return {"relations_created": 0, "items": []}
        for item in new_items:
            new_id_ = str(item.get("id") or "")
            if not new_id_:
                continue
            new_text = _memory_text(item)
            linked_ids = [str(x) for x in (linked_map.get(new_id_) or []) if x and str(x) != new_id_]
            for old_id in linked_ids:
                old_item = self.lookup_memory(old_id)
                old_text = _memory_text(old_item) if old_item else ""
                if not old_text and not linked_map:
                    continue
                relation, conf, reason = self.classify_relation(old_text, new_text, explicit=True)
                rel = self._insert_relation(
                    new_id_, old_id, relation, conf, reason=reason, old_text=old_text, new_text=new_text
                )
                if rel:
                    added.append(rel)
        return {"relations_created": len(added), "items": added}

    # Simple in-process lookup hook set by server to avoid circular imports.
    memory_lookup: Optional[Callable[[str], Optional[Dict[str, Any]]]] = None

    def lookup_memory(self, memory_id: str) -> Optional[Dict[str, Any]]:
        if self.memory_lookup is None:
            return None
        try:
            return self.memory_lookup(memory_id)
        except Exception:
            return None

    @staticmethod
    def classify_relation(old_text: str, new_text: str, explicit: bool = False) -> Tuple[str, float, str]:
        old_text = (old_text or "").strip()
        new_text = (new_text or "").strip()
        if not old_text:
            return ("linked", 0.55 if explicit else 0.35, "linked by extraction")
        sim = shingle_jaccard(old_text, new_text)
        tok = token_jaccard(old_text, new_text)
        replacement = bool(_REPLACEMENT_RE.search(new_text))
        if replacement and (sim >= 0.16 or tok >= 0.22):
            return ("updates", min(0.97, max(0.62, 0.55 + max(sim, tok) * 0.45)), "correction/replacement language with overlapping topic")
        if sim >= 0.86:
            return ("duplicate", min(0.99, max(0.8, sim)), "near-identical wording")
        if sim >= 0.48:
            return ("extends", min(0.93, 0.52 + sim * 0.4), "additional detail on the same topic")
        if explicit:
            if replacement:
                return ("updates", 0.72, "linked clarification with replacement language")
            return ("extends" if tok >= 0.25 else "linked", 0.68 if tok >= 0.25 else 0.55, "explicitly linked by extraction")
        return ("linked", 0.35, "weak lexical connection")

    def propose_relations(
        self,
        new_items: Sequence[Dict[str, Any]],
        all_items: Sequence[Dict[str, Any]],
        linked_map: Optional[Dict[str, List[str]]] = None,
        max_candidates_per_item: int = 3,
    ) -> List[Dict[str, Any]]:
        """Full relation proposal pass used by the gateway background worker."""
        linked_map = linked_map or {}
        by_id = {str(it.get("id")): it for it in all_items if it.get("id")}
        added: List[Dict[str, Any]] = []
        for item in new_items:
            new_id_ = str(item.get("id") or "")
            if not new_id_:
                continue
            new_text = _memory_text(item)
            md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
            user_id = _memory_scope(item, "user_id")
            app_id = str(md.get("app_id") or item.get("app_id") or "")
            explicit_ids = [str(x) for x in (linked_map.get(new_id_) or []) if x and str(x) != new_id_]
            handled_old: Set[str] = set()
            for old_id in explicit_ids:
                old_item = by_id.get(old_id) or self.lookup_memory(old_id)
                if not old_item:
                    continue
                old_text = _memory_text(old_item)
                relation, conf, reason = self.classify_relation(old_text, new_text, explicit=True)
                rel = self._insert_relation(
                    new_id_, old_id, relation, conf, reason=reason, old_text=old_text, new_text=new_text
                )
                if rel:
                    added.append(rel)
                handled_old.add(old_id)
            # Lexical fallback against same-scope recent memories.  No extra
            # LLM or embedding calls are made here.
            candidates: List[Tuple[float, Dict[str, Any]]] = []
            for other in all_items:
                oid = str(other.get("id") or "")
                if not oid or oid == new_id_ or oid in handled_old:
                    continue
                if _memory_scope(other, "user_id") != user_id:
                    continue
                omd = other.get("metadata") if isinstance(other.get("metadata"), dict) else {}
                if app_id and str(omd.get("app_id") or other.get("app_id") or "") not in ("", app_id):
                    continue
                if oid in set(explicit_ids):
                    continue
                other_text = _memory_text(other)
                if not other_text:
                    continue
                sim = shingle_jaccard(other_text, new_text)
                if sim < 0.30:
                    continue
                candidates.append((sim, other))
            candidates.sort(key=lambda x: x[0], reverse=True)
            for sim, other in candidates[:max_candidates_per_item]:
                other_text = _memory_text(other)
                relation, conf, reason = self.classify_relation(other_text, new_text, explicit=False)
                replacement = bool(_REPLACEMENT_RE.search(new_text))
                if relation == "linked" and not replacement:
                    continue
                rel = self._insert_relation(
                    new_id_, str(other.get("id")), relation, conf, reason=reason, old_text=other_text, new_text=new_text
                )
                if rel:
                    added.append(rel)
        return added

    def list_relations(
        self,
        *,
        status: Optional[str] = None,
        relation: Optional[str] = None,
        memory_id: Optional[str] = None,
        limit: int = 100,
        offset: int = 0,
    ) -> Dict[str, Any]:
        limit = max(1, min(500, int(limit or 100)))
        offset = max(0, int(offset or 0))
        clauses: List[str] = []
        params: List[Any] = []
        if status:
            clauses.append("status = ?")
            params.append(status)
        if relation:
            clauses.append("relation = ?")
            params.append(relation)
        if memory_id:
            clauses.append("(src_id = ? OR dst_id = ?)")
            params.extend([memory_id, memory_id])
        where = " AND ".join(clauses) if clauses else "1=1"
        total_row = self.store.query_one(
            f"SELECT COUNT(*) AS n FROM {{p}}relations WHERE {where}", tuple(params)
        ) or {}
        rows = self.store.query(
            f"SELECT * FROM {{p}}relations WHERE {where} ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?",
            tuple(params) + (limit, offset),
        )
        return {
            "count": len(rows),
            "total": int(total_row.get("n") or 0),
            "limit": limit,
            "offset": offset,
            "results": rows,
        }

    def relations_for(self, memory_id: str) -> List[Dict[str, Any]]:
        rows = self.store.query(
            "SELECT * FROM {p}relations WHERE src_id = ? OR dst_id = ? ORDER BY created_at DESC",
            (memory_id, memory_id),
        )
        out: List[Dict[str, Any]] = []
        for row in rows:
            if row.get("src_id") == memory_id:
                direction, other = "outgoing", row.get("dst_id")
            else:
                direction, other = "incoming", row.get("src_id")
            out.append(
                {
                    "id": row.get("id"),
                    "relation": row.get("relation"),
                    "status": row.get("status"),
                    "confidence": row.get("confidence"),
                    "direction": direction,
                    "memory_id": other,
                    "src_id": row.get("src_id"),
                    "dst_id": row.get("dst_id"),
                    "created_at": row.get("created_at"),
                }
            )
        return out

    def hidden_memory_ids(self) -> Set[str]:
        hidden: Set[str] = set()
        if config.HIDE_SUPERSEDED:
            # Only confirmed updates/duplicates hide memories so unreviewed
            # lexical heuristics never silently cause forgetting.
            rows = self.store.query(
                "SELECT dst_id FROM {p}relations WHERE relation IN ('updates','duplicate') "
                "AND status = 'confirmed'"
            )
            hidden.update(str(r["dst_id"]) for r in rows if r.get("dst_id"))
        declined = self.store.query(
            "SELECT memory_id FROM {p}review_queue WHERE status = 'declined' "
            "AND kind IN ('memory','inferred','inference') AND memory_id IS NOT NULL"
        )
        hidden.update(str(r["memory_id"]) for r in declined if r.get("memory_id"))
        return hidden

    def set_relation_status(self, relation_id: str, action: str, actor: str) -> Optional[Dict[str, Any]]:
        action = action.strip().lower()
        mapping = {"approve": "confirmed", "confirm": "confirmed", "decline": "declined", "undo": "suggested"}
        if action not in mapping:
            raise ValueError("action must be approve|confirm|decline|undo")
        status = mapping[action]
        rel = self.store.query_one("SELECT * FROM {p}relations WHERE id = ?", (relation_id,))
        if not rel:
            return None
        decided_at = None if status == "suggested" else now_iso()
        self.store.execute(
            "UPDATE {p}relations SET status = ?, decided_at = ? WHERE id = ?",
            (status, decided_at, relation_id),
        )
        review_status = {"confirmed": "approved", "declined": "declined", "suggested": "pending"}[status]
        self.store.execute(
            "UPDATE {p}review_queue SET status = ?, decided_at = ? WHERE relation_id = ?",
            (review_status, decided_at, relation_id),
        )
        # Bi-temporal interval update: closing dst_id on confirmed updates/duplicate
        # and reopening cleanly on decline/undo keeps as_of queries exact.
        rel_type = str(rel.get("relation") or "")
        src_id = str(rel.get("src_id") or "")
        dst_id = str(rel.get("dst_id") or "")
        if rel_type in _HIDDEN_RELATIONS and dst_id:
            if status == "confirmed":
                self.close_validity(dst_id, superseded_by=src_id or None, closed_at=decided_at)
                if src_id:
                    self.ensure_valid_from(src_id, valid_from=decided_at)
            else:
                self.reopen_validity(dst_id)
        audit(self.store, actor, f"relation_{status}", relation_id, {"relation": rel_type})
        rel["status"] = status
        rel["decided_at"] = decided_at
        return rel

    def ensure_valid_from(self, memory_id: str, valid_from: Optional[str] = None) -> None:
        if not memory_id:
            return
        now = now_iso()
        self.store.execute(
            "INSERT INTO {p}memory_validity (memory_id, valid_from, valid_until, superseded_by, updated_at) "
            "VALUES (?, ?, NULL, NULL, ?) ON CONFLICT(memory_id) DO NOTHING",
            (memory_id, valid_from or now, now),
        )

    def close_validity(
        self,
        memory_id: str,
        *,
        superseded_by: Optional[str] = None,
        closed_at: Optional[str] = None,
    ) -> None:
        if not memory_id:
            return
        ts = closed_at or now_iso()
        self.store.execute(
            "INSERT INTO {p}memory_validity (memory_id, valid_from, valid_until, superseded_by, updated_at) "
            "VALUES (?, NULL, ?, ?, ?) ON CONFLICT(memory_id) DO UPDATE SET "
            "valid_until = excluded.valid_until, superseded_by = excluded.superseded_by, updated_at = excluded.updated_at",
            (memory_id, ts, superseded_by, ts),
        )

    def reopen_validity(self, memory_id: str) -> None:
        if not memory_id:
            return
        self.store.execute(
            "UPDATE {p}memory_validity SET valid_until = NULL, superseded_by = NULL, updated_at = ? "
            "WHERE memory_id = ?",
            (now_iso(), memory_id),
        )

    def get_validity(self, memory_id: str, fallback_created_at: Optional[str] = None) -> Dict[str, Any]:
        row = self.store.query_one(
            "SELECT memory_id, valid_from, valid_until, superseded_by, updated_at "
            "FROM {p}memory_validity WHERE memory_id = ?",
            (memory_id,),
        )
        if row:
            return {
                "memory_id": memory_id,
                "valid_from": row.get("valid_from") or fallback_created_at,
                "valid_until": row.get("valid_until"),
                "superseded_by": row.get("superseded_by"),
                "is_current": not bool(row.get("valid_until")),
                "updated_at": row.get("updated_at"),
            }
        return {
            "memory_id": memory_id,
            "valid_from": fallback_created_at,
            "valid_until": None,
            "superseded_by": None,
            "is_current": True,
            "updated_at": None,
        }

    def validity_map(self) -> Dict[str, Dict[str, Any]]:
        rows = self.store.query(
            "SELECT memory_id, valid_from, valid_until, superseded_by, updated_at FROM {p}memory_validity"
        )
        return {str(r["memory_id"]): r for r in rows if r.get("memory_id")}

    def list_review(self, *, status: str = "pending", kind: Optional[str] = None, limit: int = 100, offset: int = 0) -> Dict[str, Any]:
        limit = max(1, min(500, int(limit or 100)))
        offset = max(0, int(offset or 0))
        clauses: List[str] = []
        params: List[Any] = []
        if status and status != "all":
            clauses.append("status = ?")
            params.append(status)
        if kind:
            clauses.append("kind = ?")
            params.append(kind)
        where = " AND ".join(clauses) if clauses else "1=1"
        total_row = self.store.query_one(
            f"SELECT COUNT(*) AS n FROM {{p}}review_queue WHERE {where}", tuple(params)
        ) or {}
        rows = self.store.query(
            f"SELECT * FROM {{p}}review_queue WHERE {where} ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?",
            tuple(params) + (limit, offset),
        )
        for row in rows:
            row["payload"] = jload(row.get("payload"), {}) or {}
        return {
            "count": len(rows),
            "total": int(total_row.get("n") or 0),
            "limit": limit,
            "offset": offset,
            "results": rows,
        }

    def decide_review(self, review_id: str, action: str, actor: str) -> Optional[Dict[str, Any]]:
        action = action.strip().lower()
        if action not in ("approve", "decline", "undo"):
            raise ValueError("action must be approve|decline|undo")
        row = self.store.query_one("SELECT * FROM {p}review_queue WHERE id = ?", (review_id,))
        if not row:
            return None
        if row.get("relation_id"):
            rel_action = {"approve": "confirm", "decline": "decline", "undo": "undo"}[action]
            self.set_relation_status(str(row["relation_id"]), rel_action, actor)
            refreshed = self.store.query_one("SELECT * FROM {p}review_queue WHERE id = ?", (review_id,))
            if refreshed:
                refreshed["payload"] = jload(refreshed.get("payload"), {}) or {}
            return refreshed
        if row.get("kind") == "duplicate":
            payload = jload(row.get("payload"), {}) or {}
            ids = payload.get("memory_ids") if isinstance(payload, dict) else None
            if isinstance(ids, list) and len(ids) == 2:
                newer, older = str(ids[0]), str(ids[1])
                rel = None
                if action == "approve":
                    rel = self._insert_relation(
                        newer,
                        older,
                        "duplicate",
                        float(payload.get("similarity") or 0.9),
                        status="confirmed",
                        reason="duplicate review approved",
                        create_review=False,
                        old_text=str(payload.get("old_text") or ""),
                        new_text=str(payload.get("new_text") or ""),
                    )
                if rel is not None:
                    ts_now = now_iso()
                    self.store.execute(
                        "UPDATE {p}relations SET status = 'confirmed', decided_at = ? WHERE id = ?",
                        (ts_now, rel.get("id")),
                    )
                    self.close_validity(older, superseded_by=newer, closed_at=ts_now)
                    self.ensure_valid_from(newer, valid_from=ts_now)
                    rel["status"] = "confirmed"
                status = {"approve": "approved", "decline": "declined", "undo": "pending"}[action]
                decided_at = None if status == "pending" else now_iso()
                self.store.execute(
                    "UPDATE {p}review_queue SET status = ?, decided_at = ?, relation_id = ? WHERE id = ?",
                    (status, decided_at, (rel or {}).get("id") or row.get("relation_id"), review_id),
                )
                audit(
                    self.store,
                    actor,
                    f"review_{action}",
                    review_id,
                    {"kind": "duplicate", "memory_ids": [newer, older], "relation_id": (rel or {}).get("id")},
                )
                row["status"] = status
                row["decided_at"] = decided_at
                row["relation_id"] = (rel or {}).get("id") or row.get("relation_id")
                row["payload"] = payload
                return row
        status = {"approve": "approved", "decline": "declined", "undo": "pending"}[action]
        decided_at = None if status == "pending" else now_iso()
        self.store.execute(
            "UPDATE {p}review_queue SET status = ?, decided_at = ? WHERE id = ?",
            (status, decided_at, review_id),
        )
        audit(self.store, actor, f"review_{action}", review_id, {"kind": row.get("kind"), "memory_id": row.get("memory_id")})
        row["status"] = status
        row["decided_at"] = decided_at
        row["payload"] = jload(row.get("payload"), {}) or {}
        return row

    # ------------------------------------------------------------- forgetting
    def create_forget_preview(
        self,
        *,
        owner_id: str,
        query: str,
        user_id: Optional[str],
        app_id: Optional[str],
        agent_id: Optional[str],
        candidates: List[Dict[str, Any]],
        ttl_seconds: int = 900,
    ) -> Dict[str, Any]:
        token = "fgt_" + uuid.uuid4().hex
        now = datetime.now(timezone.utc)
        expires = now + timedelta(seconds=max(60, min(3600, int(ttl_seconds or 900))))
        slim = []
        for c in candidates[:100]:
            slim.append(
                {
                    "id": c.get("id"),
                    "memory": _clip(c.get("memory") or "", 400),
                    "score": c.get("score"),
                    "kind": (c.get("metadata") or {}).get("kind"),
                    "app_id": c.get("app_id") or (c.get("metadata") or {}).get("app_id"),
                    "created_at": c.get("created_at"),
                }
            )
        self.store.execute(
            "INSERT INTO {p}forget_previews (token, owner_id, user_id, app_id, agent_id, query, candidates, created_at, expires_at, used_at) "
            "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            (
                token, owner_id, user_id, app_id, agent_id, query[:500], jdump(slim),
                now.isoformat(timespec="seconds"), expires.isoformat(timespec="seconds"), None,
            ),
        )
        return {
            "token": token,
            "query": query,
            "candidates": slim,
            "count": len(slim),
            "dry_run": True,
            "expires_at": expires.isoformat(timespec="seconds"),
            "requires_confirm": True,
        }

    def get_forget_preview(self, token: str) -> Optional[Dict[str, Any]]:
        row = self.store.query_one("SELECT * FROM {p}forget_previews WHERE token = ?", (token,))
        if not row:
            return None
        row["candidates"] = jload(row.get("candidates"), []) or []
        return row

    def claim_forget_preview(self, token: str) -> bool:
        """Atomically mark an unused preview token as consumed."""
        changed = self.store.execute(
            "UPDATE {p}forget_previews SET used_at = ? WHERE token = ? AND used_at IS NULL",
            (now_iso(), token),
        )
        return changed == 1

    def mark_forget_preview_used(self, token: str) -> None:
        self.store.execute(
            "UPDATE {p}forget_previews SET used_at = ? WHERE token = ?", (now_iso(), token)
        )

    def relation_exists(self, src_id: str, dst_id: str, relation: str) -> bool:
        return bool(
            self.store.query_one(
                "SELECT id FROM {p}relations WHERE src_id = ? AND dst_id = ? AND relation = ?",
                (src_id, dst_id, relation),
            )
        )


def create_relation_review(store: ExtensionStore, kind: str, payload: Dict[str, Any], memory_id: Optional[str] = None) -> str:
    rid = new_id("rev")
    store.execute(
        "INSERT INTO {p}review_queue (id, kind, memory_id, relation_id, payload, status, created_at, decided_at) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        (rid, kind, memory_id, None, jdump(payload), "pending", now_iso(), None),
    )
    return rid


# ---------------------------------------------------------------------------
# Dreaming / consolidation worker (opt-in, suggestions only, never destructive)
# ---------------------------------------------------------------------------

def _seen_duplicate_pairs(store: ExtensionStore) -> Set[Tuple[str, str]]:
    """Return pairs already queued, approved, or declined so reviews never loop."""
    rows = store.query(
        "SELECT payload FROM {p}review_queue WHERE kind = 'duplicate' "
        "AND status IN ('pending', 'approved', 'declined')"
    )
    pairs: Set[Tuple[str, str]] = set()
    for row in rows:
        payload = jload(row.get("payload"), {}) or {}
        ids = payload.get("memory_ids") if isinstance(payload, dict) else None
        if isinstance(ids, list) and len(ids) == 2:
            pairs.add(tuple(sorted(str(x) for x in ids)))
    return pairs


def run_dream_cycle(
    store: ExtensionStore,
    items: Sequence[Dict[str, Any]],
    *,
    dry_run: bool = False,
    hidden_ids: Optional[Set[str]] = None,
    max_reviews: int = config.DREAMING_MAX_REVIEWS,
    dup_threshold: float = config.DREAMING_DUP_THRESHOLD,
    session_days: int = config.DREAMING_SESSION_DAYS,
) -> Dict[str, Any]:
    stats = {
        "dry_run": bool(dry_run),
        "considered": len(items),
        "duplicates_found": 0,
        "expiry_found": 0,
        "reviews_created": 0,
        "summaries_updated": 0,
        "truncated": False,
    }
    max_reviews = max(1, int(max_reviews or 25))
    created = 0
    hidden = hidden_ids or set()
    now_dt = datetime.now(timezone.utc)
    seen_pairs = _seen_duplicate_pairs(store)

    active_items: List[Dict[str, Any]] = []
    for it in items:
        mid = str(it.get("id") or "")
        if not mid or mid in hidden:
            continue
        md = it.get("metadata") if isinstance(it.get("metadata"), dict) else {}
        if str(md.get("review_status") or "").lower() == "declined":
            continue
        exp = parse_dt(md.get("expiration_date") or it.get("expiration_date"))
        if exp and exp <= now_dt:
            continue
        active_items.append(it)

    # Compare only within the same (user_id, app_id) scope so dreaming never
    # leaks or merges memories across tenants.
    by_scope: Dict[Tuple[str, str], List[Dict[str, Any]]] = defaultdict(list)
    for it in active_items:
        text = _memory_text(it)
        if len(text) < 24:
            continue
        md = it.get("metadata") if isinstance(it.get("metadata"), dict) else {}
        user = _memory_scope(it, "user_id") or ""
        app = str(md.get("app_id") or it.get("app_id") or "")
        by_scope[(user, app)].append(it)

    dup_seen: Set[Tuple[str, str]] = set()
    for (_user, _app), scope_items in by_scope.items():
        scope_items.sort(key=lambda x: str(x.get("created_at") or ""), reverse=True)
        visible = scope_items[:400]
        for i, a in enumerate(visible):
            ta = _memory_text(a)
            for b in visible[i + 1 :]:
                tb = _memory_text(b)
                if abs(len(ta) - len(tb)) > max(len(ta), len(tb)) * 0.72:
                    continue
                sim = shingle_jaccard(ta, tb)
                if sim < dup_threshold:
                    continue
                id_a, id_b = str(a.get("id")), str(b.get("id"))
                pair = tuple(sorted((id_a, id_b)))
                if pair in seen_pairs or pair in dup_seen:
                    continue
                newer, older = (a, b) if str(a.get("created_at") or "") >= str(b.get("created_at") or "") else (b, a)
                dup_seen.add(pair)
                stats["duplicates_found"] += 1
                if created >= max_reviews:
                    stats["truncated"] = True
                    continue
                if not dry_run:
                    create_relation_review(
                        store,
                        "duplicate",
                        {
                            "memory_ids": [newer.get("id"), older.get("id")],
                            "suggested_relation": "duplicate",
                            "similarity": round(sim, 4),
                            "new_text": _clip(_memory_text(newer), 240),
                            "old_text": _clip(_memory_text(older), 240),
                            "action_hint": "approve hides the older record from default search (soft supersede); decline keeps both",
                        },
                        memory_id=str(older.get("id")),
                    )
                    created += 1
                    stats["reviews_created"] += 1
    # Stale session summaries -> expiry suggestion (never auto-applied).
    existing_expiry: Set[str] = set()
    for row in store.query(
        "SELECT payload FROM {p}review_queue WHERE kind = 'expiry' "
        "AND status IN ('pending', 'approved', 'declined')"
    ):
        payload = jload(row.get("payload"), {}) or {}
        if isinstance(payload, dict) and payload.get("memory_id"):
            existing_expiry.add(str(payload["memory_id"]))
    for item in active_items:
        md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
        if str(md.get("kind") or "") != "session_summary":
            continue
        if md.get("expiration_date") or item.get("expiration_date"):
            continue
        age = age_days(item.get("created_at"))
        if age is None or age < session_days:
            continue
        mid = str(item.get("id") or "")
        if not mid or mid in existing_expiry:
            continue
        existing_expiry.add(mid)
        stats["expiry_found"] += 1
        if created >= max_reviews:
            stats["truncated"] = True
            continue
        if not dry_run:
            create_relation_review(
                store,
                "expiry",
                {
                    "memory_id": mid,
                    "age_days": round(age, 1),
                    "suggestion": "expire session summary",
                    "text": _clip(_memory_text(item), 240),
                    "action_hint": "review only; expiry is applied explicitly by an operator",
                },
                memory_id=mid,
            )
            created += 1
            stats["reviews_created"] += 1
    # Deterministic bucket summaries persisted for the Profile drawer.
    if not dry_run:
        groups: Dict[Tuple[str, str], List[Dict[str, Any]]] = defaultdict(list)
        for item in items:
            md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
            user = _memory_scope(item, "user_id") or "unknown"
            app = str(md.get("app_id") or item.get("app_id") or "unknown")
            groups[(user, app)].append(item)
        now = now_iso()
        for (user, app), group in groups.items():
            highlights: List[str] = []
            for it in sorted(
                group,
                key=lambda x: (
                    str((x.get("metadata") or {}).get("kind") or "") in ("decision", "error_resolution"),
                    str(x.get("updated_at") or x.get("created_at") or ""),
                ),
                reverse=True,
            ):
                text = _clip(_memory_text(it), 170)
                if text and text not in highlights:
                    highlights.append(text)
                if len(highlights) >= 5:
                    break
            summary_obj = {
                "generated_at": now,
                "total": len(group),
                "highlights": highlights,
                "kinds": dict(
                    Counter(str((x.get("metadata") or {}).get("kind") or "record") for x in group)
                ),
            }
            summary_text = jdump(summary_obj)
            existing = store.query_one(
                "SELECT summary FROM {p}profile_summaries WHERE user_id = ? AND app_id = ? AND bucket = ?",
                (user, app, "overview"),
            )
            if existing and existing.get("summary") == summary_text:
                continue
            store.execute(
                "INSERT INTO {p}profile_summaries (user_id, app_id, bucket, summary, memory_count, updated_at) "
                "VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT(user_id, app_id, bucket) DO UPDATE SET "
                "summary = excluded.summary, memory_count = excluded.memory_count, updated_at = excluded.updated_at",
                (user, app, "overview", summary_text, len(group), now),
            )
            stats["summaries_updated"] += 1
    return stats


class DreamingWorker:
    """Single daemon thread; disabled unless MEM0_DREAMING_ENABLED=true."""

    def __init__(
        self,
        read_cb: Callable[[], List[Dict[str, Any]]],
        store: ExtensionStore,
        hidden_ids_cb: Optional[Callable[[], Set[str]]] = None,
    ):
        self.read_cb = read_cb
        self.store = store
        self.hidden_ids_cb = hidden_ids_cb
        self._stop = threading.Event()
        self._thread: Optional[threading.Thread] = None
        self._lock = threading.Lock()
        self.last_run: Optional[str] = None
        self.last_error: Optional[str] = None
        self.last_stats: Dict[str, Any] = {}
        self.runs = 0

    def start(self) -> None:
        if self._thread and self._thread.is_alive():
            return
        self._stop.clear()
        self._thread = threading.Thread(target=self._loop, name="mem0-dreaming", daemon=True)
        self._thread.start()

    def stop(self, timeout: float = 3.0) -> None:
        self._stop.set()
        if self._thread and self._thread.is_alive():
            self._thread.join(timeout=timeout)

    def _loop(self) -> None:
        while not self._stop.wait(config.DREAMING_INTERVAL):
            try:
                self.run_once(dry_run=False)
            except Exception as exc:  # pragma: no cover
                LOG.warning("dreaming cycle failed: %s", str(exc)[:200])

    def run_once(self, dry_run: bool = False) -> Dict[str, Any]:
        with self._lock:
            try:
                items = self.read_cb()
                hidden = self.hidden_ids_cb() if self.hidden_ids_cb is not None else set()
                stats = run_dream_cycle(self.store, items, dry_run=dry_run, hidden_ids=hidden)
                if not dry_run:
                    self.runs += 1
                    self.last_run = now_iso()
                    self.last_stats = stats
                    self.last_error = None
                return stats
            except Exception as exc:
                self.last_error = f"{type(exc).__name__}: {str(exc)[:200]}"
                raise

    def status(self) -> Dict[str, Any]:
        with self._lock:
            return {
                "enabled": config.DREAMING_ENABLED,
                "interval_seconds": config.DREAMING_INTERVAL,
                "running": bool(self._thread and self._thread.is_alive()),
                "runs": self.runs,
                "last_run": self.last_run,
                "last_error": self.last_error,
                "last_stats": dict(self.last_stats),
                "max_reviews_per_cycle": config.DREAMING_MAX_REVIEWS,
            }


# ---------------------------------------------------------------------------
# v1.1 zero-LLM-cost intelligence:
#   - CoreMemoryService (Letta-style editable core memory blocks)
#   - lexical_hybrid_fuse (Hindsight-style BM25-weighted exact-token RRF)
#   - reflect_memories (Hindsight-style deterministic observation clustering)
#   - is_valid_at (Graphiti-style lightweight bi-temporal filter)
# ---------------------------------------------------------------------------

_BLOCK_NAME_RE = re.compile(r"^[a-z0-9][a-z0-9_-]{1,31}$")
_EXACT_TOKEN_RE = re.compile(r"[A-Za-z0-9_./:-]{2,}")
_STOPWORDS_HYBRID = {
    "the", "and", "for", "with", "from", "this", "that", "have", "what", "how",
    "are", "was", "were", "can", "will", "not", "but", "into", "about", "does",
    "by", "when", "using", "used", "use", "during", "while", "after", "before",
    "in", "on", "at", "to", "of", "is", "be", "as", "an", "or", "it", "no", "if",
    "code", "script", "file", "files", "tool", "command", "executing", "execute",
    "execution", "running", "run", "project", "memory", "memories", "user", "agent",
    "coding", "session", "date", "december", "january", "february", "march", "april",
    "may", "june", "july", "august", "september", "october", "november", "workspace",
    "latest", "current", "tell", "show", "give", "please", "check", "explain",
    "should", "could", "would", "their", "there", "these", "those", "where",
    "still", "make", "made", "like", "just", "very", "more", "most", "also", "only",
    "yang", "untuk", "dengan", "dari", "pada", "atau", "juga", "bisa", "akan",
    "sudah", "belum", "tidak", "kalau", "bagaimana", "cara", "apakah", "sekarang",
    "dan", "di", "ke", "ini", "itu", "saat", "oleh", "ada",
    "saya", "kamu", "apa", "lagi", "yg", "nya", "bikin", "paling", "buat",
}
_REFLECT_KINDS = {"error_resolution", "project_learning", "decision", "verification", "implementation"}

# v1.2 zero-LLM-cost accuracy & freshness guards:
#   - normalize_memory_kind: reclassify non-error memories stamped error_resolution
#   - apply_version_freshness: demote superseded release memories in default search
_REAL_ERROR_RE = re.compile(
    r"\b(?:errors?|bugs?|fail(?:s|ed|ing|ure)?|fix(?:es|ed|ing)?|hotfix|crash(?:es|ed|ing)?|"
    r"exceptions?|timeouts?|timed?\s*out|nameerror|typeerror|valueerror|keyerror|"
    r"syntax(?:error)?|traceback|panic|broken|clipping|clipped|truncat(?:ed|ion)|"
    r"denied|blocked|reject(?:ed|s)?|mismatch|invalid|missing|duplicate|issues?|"
    r"problems?|regressions?|leak(?:s|ed|ing)?|outages?|corrupt(?:ed|ion)?|hung|"
    r"stuck|oom|garbled|unreadable|overflow|deadlock|race\s+condition|conflicts?|"
    r"wrong|misclassif(?:ied|ication)|retry\s+storm|high\s+latency|tail\s+latency|"
    r"bottlenecks?|not\s+working|unable\s+to|cannot\s+(?:connect|load|start|find|read|write|parse|open|run)|"
    r"400|401|403|404|408|409|422|429|500|502|503|504|e\d{4}|"
    r"perbaikan|gagal|rusak|ngebug|terpotong|macet|bocor)\b",
    re.IGNORECASE,
)
_DECISION_NORM_RE = re.compile(
    r"\b(?:decided|decision|prefers?|preferred|wants?|policy|policies|rule|rules|"
    r"convention|conventions|always|never|must|do\s+not\s+touch|excluded?|"
    r"opted?\s+to|keputusan|lebih\s+suka|jangan|selalu|tidak\s+usah)\b",
    re.IGNORECASE,
)
_VERIFICATION_NORM_RE = re.compile(
    r"\b(?:verified|passed|validated|confirmed|smoke\s+test|all\s+\d+\s+tests?|"
    r"published|released|release\s+v?\d|msi|ci\s+run|exit\s+0|successfully\s+built)\b",
    re.IGNORECASE,
)
_IMPLEMENTATION_NORM_RE = re.compile(
    r"\b(?:implemented|added|includes?|created|updated|configured|deployed|"
    r"refactored|migrated|supports?|uses?|architecture|built|upgraded|"
    r"integrated|wired|enabled|installed|script)\b",
    re.IGNORECASE,
)
_RELEASE_CTX_RE = re.compile(
    r"\b(?:release[ds]?|published|bumped|tag(?:ged)?|msi|portable|installer|changelog|includes?|version)\b",
    re.IGNORECASE,
)
_SUBJECT_VER_RE = re.compile(
    r"\b([a-z][a-z0-9_-]{2,24})(?:\s+(ext|extension|gateway|server|plugin|app|desktop|monitor|cli|release|version|v)){0,2}\s+v?(\d+)\.(\d+)\.(\d+)\b",
    re.IGNORECASE,
)
_IGNORED_VER_SUBJECTS = {
    "the", "and", "for", "with", "from", "was", "were", "has", "have", "into",
    "version", "release", "releases", "build", "tag", "updated", "current", "latest",
    "python", "node", "nodejs", "rust", "cargo", "egui", "tauri", "postgres",
    "postgresql", "pgvector", "docker", "windows", "powershell", "pwsh", "linux",
    "ubuntu", "debian", "tailwind", "tailwindcss", "react", "next", "nextjs",
    "vue", "vite", "fastmcp", "fastapi", "openai", "gemini", "qwen", "llama",
    "typescript", "javascript", "uvicorn", "httpx", "pytest", "sqlite", "git",
}
_HISTORICAL_QUERY_RE = re.compile(
    r"\b(?:history|changelog|previous|older|old|earlier|sebelumnya|riwayat|lama|compare|diff|rollback|downgrade)\b",
    re.IGNORECASE,
)
_QUERY_SEMVER_RE = re.compile(r"\bv?(\d+\.\d+\.\d+)\b")


def normalize_memory_kind(text: str, current_kind: Optional[str]) -> str:
    """Conservatively normalize misclassified memory kinds (0 LLM calls).

    Leaves genuine ``error_resolution`` memories and explicit non-error kinds
    untouched. Only reclassifies ``error_resolution`` entries that carry no
    error/bug/fix/outage/HTTP-error signal (often stamped from session-level
    ``capture_mode='self_learning'``) or missing/``record`` labels.
    """
    raw = str(current_kind or "").strip().lower()
    txt = str(text or "").strip()
    if not txt:
        return raw or "record"
    if raw in ("session_summary", "session_digest", "decision", "implementation", "verification"):
        return raw
    if raw == "error_resolution":
        if _REAL_ERROR_RE.search(txt):
            return "error_resolution"
        if _DECISION_NORM_RE.search(txt):
            return "decision"
        if _VERIFICATION_NORM_RE.search(txt):
            return "verification"
        if _IMPLEMENTATION_NORM_RE.search(txt):
            return "implementation"
        return "project_learning"
    if raw in ("", "record", "missing", "memory"):
        if _REAL_ERROR_RE.search(txt):
            return "error_resolution"
        if _DECISION_NORM_RE.search(txt):
            return "decision"
        if _VERIFICATION_NORM_RE.search(txt):
            return "verification"
        if _IMPLEMENTATION_NORM_RE.search(txt):
            return "implementation"
        return "project_learning"
    return raw


def _extract_release_tracks(text: str) -> Dict[Tuple[str, int], Tuple[int, int, int]]:
    """Extract highest semver per ``(subject_track, major)`` from a release memory."""
    if not text or not _RELEASE_CTX_RE.search(text):
        return {}
    tracks: Dict[Tuple[str, int], Tuple[int, int, int]] = {}
    low = text.lower()
    for match in _SUBJECT_VER_RE.finditer(text):
        base = match.group(1).lower()
        if base in _IGNORED_VER_SUBJECTS:
            continue
        if base in ("desktop", "monitor") and any(tok in low for tok in ("mem0", "mcp", "core memory", "bi-temporal", "reflect")):
            base = "mem0"
        qual = (match.group(2) or "").lower()
        if qual in ("ext", "extension"):
            track = f"{base}:ext"
        elif qual in ("gateway", "server", "plugin"):
            track = f"{base}:{qual}"
        else:
            track = base
        ver = (int(match.group(3)), int(match.group(4)), int(match.group(5)))
        key = (track, ver[0])
        prev = tracks.get(key)
        if prev is None or ver > prev:
            tracks[key] = ver
    return tracks


def apply_version_freshness(
    results: List[Dict[str, Any]],
    query: str,
    corpus: Sequence[Dict[str, Any]],
) -> Tuple[List[Dict[str, Any]], int]:
    """Demote stale release/version memories relative to the latest seen version.

    Skips demotion if the query asks for a specific version string or asks for
    history/changelog/comparison. Multiplies both ``score`` and ``_rrf_score``
    so hybrid RRF sorting honors freshness without deleting older memories.
    """
    if not results or not corpus:
        return list(results), 0
    if _HISTORICAL_QUERY_RE.search(str(query or "")):
        return list(results), 0
    requested_vers = {m.group(1) for m in _QUERY_SEMVER_RE.finditer(str(query or ""))}

    latest_by_track: Dict[Tuple[str, int], Tuple[int, int, int]] = {}
    for item in corpus:
        if not isinstance(item, dict):
            continue
        tracks = _extract_release_tracks(_memory_text(item))
        for key, ver in tracks.items():
            prev = latest_by_track.get(key)
            if prev is None or ver > prev:
                latest_by_track[key] = ver
    if not latest_by_track:
        return list(results), 0

    out: List[Dict[str, Any]] = []
    demoted = 0
    has_rrf = any(isinstance(it, dict) and it.get("_rrf_score") is not None for it in results)
    for item in results:
        clone = dict(item)
        tracks = _extract_release_tracks(_memory_text(clone))
        worst_mult = 1.0
        fresh_meta: Optional[Dict[str, Any]] = None
        for key, ver in tracks.items():
            latest = latest_by_track.get(key)
            if latest is None or ver >= latest:
                continue
            ver_str = f"{ver[0]}.{ver[1]}.{ver[2]}"
            if ver_str in requested_vers:
                continue
            if latest[1] > ver[1]:
                behind = (latest[1] - ver[1]) * 10 + max(1, latest[2] - ver[2])
            else:
                behind = latest[2] - ver[2]
            mult = max(0.60, round(0.82 ** min(3, max(1, behind)), 4))
            if mult < worst_mult:
                worst_mult = mult
                fresh_meta = {
                    "track": key[0],
                    "version": ver_str,
                    "latest": f"{latest[0]}.{latest[1]}.{latest[2]}",
                    "multiplier": mult,
                }
        if worst_mult < 1.0:
            demoted += 1
            score = float(clone.get("score") or 0.0)
            clone["score"] = round(score * worst_mult, 6)
            if clone.get("_rrf_score") is not None:
                clone["_rrf_score"] = round(float(clone["_rrf_score"]) * worst_mult, 6)
            if fresh_meta is not None:
                clone["_version_freshness"] = fresh_meta
        out.append(clone)

    if demoted > 0:
        if has_rrf:
            out.sort(
                key=lambda m: (float(m.get("_rrf_score") or 0.0), float(m.get("score") or 0.0)),
                reverse=True,
            )
        else:
            out.sort(key=lambda m: float(m.get("score") or 0.0), reverse=True)
    return out, demoted


class CoreMemoryService:
    """Bounded, self-editable core memory blocks stored in context_entries."""

    def __init__(self, store: ExtensionStore, max_total_chars: Optional[int] = None):
        self.store = store
        self.max_total_chars = int(max_total_chars or config.CORE_MEMORY_MAX_CHARS)

    @staticmethod
    def _validate_block(block: str) -> str:
        name = str(block or "").strip().lower()
        if not _BLOCK_NAME_RE.match(name):
            raise ValueError("block name must match [a-z0-9][a-z0-9_-]{1,31}")
        return name

    @staticmethod
    def _key(user_id: str, app_id: Optional[str], block: str) -> str:
        u = quote(user_id, safe="")
        a = quote(app_id or "*", safe="")
        return f"core:{u}:{a}:{block}"

    def list_blocks(self, user_id: str, app_id: Optional[str] = None) -> Dict[str, Any]:
        u = str(user_id or "").strip()
        a = str(app_id or "").strip() or None
        rows = self.store.query(
            "SELECT scope_key, user_id, app_id, text, updated_at FROM {p}context_entries "
            "WHERE kind = 'core' AND user_id = ? ORDER BY scope_key",
            (u,),
        )
        blocks: List[Dict[str, Any]] = []
        total_chars = 0
        for row in rows:
            row_app = row.get("app_id")
            if a and row_app and row_app != a:
                continue
            if not a and row_app:
                continue
            parts = str(row.get("scope_key") or "").split(":")
            block = parts[-1] if parts else "default"
            text = str(row.get("text") or "")
            total_chars += len(text)
            blocks.append(
                {
                    "block": block,
                    "user_id": u,
                    "app_id": row_app,
                    "text": text,
                    "chars": len(text),
                    "updated_at": row.get("updated_at"),
                }
            )
        return {
            "blocks": blocks,
            "total_chars": total_chars,
            "max_total_chars": self.max_total_chars,
        }

    def get_block(self, user_id: str, block: str, app_id: Optional[str] = None) -> Optional[Dict[str, Any]]:
        b = self._validate_block(block)
        u = str(user_id or "").strip()
        a = str(app_id or "").strip() or None
        row = self.store.query_one(
            "SELECT scope_key, user_id, app_id, text, updated_at FROM {p}context_entries "
            "WHERE scope_key = ?",
            (self._key(u, a, b),),
        )
        if not row:
            return None
        text = str(row.get("text") or "")
        return {
            "block": b,
            "user_id": u,
            "app_id": row.get("app_id"),
            "text": text,
            "chars": len(text),
            "updated_at": row.get("updated_at"),
        }

    def set_block(
        self,
        user_id: str,
        block: str,
        text: str,
        *,
        app_id: Optional[str] = None,
        actor: str = "core_memory",
    ) -> Dict[str, Any]:
        b = self._validate_block(block)
        u = str(user_id or "").strip()
        if not u:
            raise ValueError("user_id is required")
        a = str(app_id or "").strip() or None
        if not isinstance(text, str):
            raise ValueError("text must be a string")
        value = text.strip()
        if not value:
            raise ValueError("text must be non-empty")
        existing = self.list_blocks(u, app_id=a)["blocks"]
        other_chars = sum(int(item["chars"]) for item in existing if item["block"] != b)
        if other_chars + len(value) > self.max_total_chars:
            raise ValueError(
                f"core memory budget exceeded ({other_chars + len(value)} > {self.max_total_chars} chars)"
            )
        key = self._key(u, a, b)
        now = now_iso()
        self.store.execute(
            "INSERT INTO {p}context_entries (scope_key, kind, user_id, app_id, text, updated_at) "
            "VALUES (?, 'core', ?, ?, ?, ?) ON CONFLICT(scope_key) DO UPDATE SET "
            "text = excluded.text, updated_at = excluded.updated_at",
            (key, u, a, value, now),
        )
        audit(self.store, actor, "core_memory_set", key, {"block": b, "chars": len(value)})
        return {"block": b, "user_id": u, "app_id": a, "text": value, "chars": len(value), "updated_at": now}

    def delete_block(
        self,
        user_id: str,
        block: str,
        *,
        app_id: Optional[str] = None,
        actor: str = "core_memory",
    ) -> bool:
        b = self._validate_block(block)
        u = str(user_id or "").strip()
        a = str(app_id or "").strip() or None
        key = self._key(u, a, b)
        changed = self.store.execute("DELETE FROM {p}context_entries WHERE scope_key = ?", (key,))
        if changed > 0:
            audit(self.store, actor, "core_memory_delete", key, {"block": b})
        return changed > 0


def is_valid_at(
    item: Dict[str, Any],
    as_of: Optional[datetime],
    validity_by_id: Dict[str, Dict[str, Any]],
) -> bool:
    """Return True when ``item`` is valid at ``as_of`` (bi-temporal check)."""
    if as_of is None:
        return True
    mid = str(item.get("id") or "")
    vrow = validity_by_id.get(mid) or {}
    vfrom = parse_dt(vrow.get("valid_from") or item.get("created_at"))
    vuntil = parse_dt(vrow.get("valid_until"))
    if vfrom is not None and vfrom > as_of:
        return False
    if vuntil is not None and vuntil <= as_of:
        return False
    return True


def _query_lex_terms(query: str) -> List[str]:
    terms: List[str] = []
    seen: Set[str] = set()
    for match in _EXACT_TOKEN_RE.finditer(str(query or "")):
        raw = match.group(0).strip(".,;:!?()[]{}\"'`")
        if len(raw) < 2:
            continue
        low = raw.lower()
        if low in _STOPWORDS_HYBRID or low in seen:
            continue
        seen.add(low)
        terms.append(low)
    return terms[:16]


def _is_technical_term(term: str) -> bool:
    return any(ch in term for ch in ("_", "/", ".", "-", ":")) or any(ch.isdigit() for ch in term)


def lexical_hybrid_fuse(
    vector_results: List[Dict[str, Any]],
    corpus: Sequence[Dict[str, Any]],
    query: str,
    *,
    overfetch: int = 25,
    lexical_weight: float = 0.9,
) -> Tuple[List[Dict[str, Any]], int]:
    """Fuse vector hits with BM25-weighted exact-token matches via RRF.

    Zero LLM calls and preserves original vector ``score`` values so upstream
    thresholds stay meaningful while promoting exact symbol/error-code hits.
    Returns ``(fused_results, lexical_added_count)``.
    """
    terms = _query_lex_terms(query)
    if not terms or not corpus or lexical_weight <= 0.0:
        return list(vector_results), 0

    term_patterns: Dict[str, Optional[re.Pattern[str]]] = {
        term: (
            None
            if (_is_technical_term(term) or len(term) >= 5)
            else re.compile(rf"(?<![A-Za-z0-9_]){re.escape(term)}(?![A-Za-z0-9_])")
        )
        for term in terms
    }

    def _term_count(text: str, term: str) -> int:
        pat = term_patterns[term]
        if pat is None:
            return text.count(term)
        return len(pat.findall(text))

    n_docs = len(corpus)
    doc_texts: List[Tuple[str, Dict[str, Any], str]] = []
    df: Counter = Counter()
    total_len = 0
    for item in corpus:
        mid = str(item.get("id") or "")
        if not mid:
            continue
        text = _memory_text(item).lower()
        if not text:
            continue
        total_len += len(text)
        doc_texts.append((mid, item, text))
        for term in terms:
            pat = term_patterns[term]
            if (term in text) if pat is None else bool(pat.search(text)):
                df[term] += 1
    if not doc_texts:
        return list(vector_results), 0

    avg_len = max(1.0, total_len / len(doc_texts))
    lex_scored: List[Tuple[float, str, Dict[str, Any], int]] = []
    for mid, item, text in doc_texts:
        score = 0.0
        matched = 0
        dl_norm = 0.5 + 0.5 * (len(text) / avg_len)
        for term in terms:
            tf_raw = _term_count(text, term)
            if tf_raw <= 0:
                continue
            matched += 1
            tf = min(5, tf_raw)
            idf = math.log(1.0 + (n_docs - df[term] + 0.5) / (df[term] + 0.5))
            boost = 1.6 if _is_technical_term(term) else 1.0
            score += idf * boost * (tf * 2.2) / (tf + 1.2 * dl_norm)
        if matched > 0 and score > 0.0:
            # Prefer docs matching multiple distinct query terms.
            coverage = matched / len(terms)
            lex_scored.append((score * (0.65 + 0.7 * coverage), mid, item, matched))
    lex_scored.sort(key=lambda x: x[0], reverse=True)
    lex_top = lex_scored[: max(10, overfetch)]
    if not lex_top:
        return list(vector_results), 0

    vec_rank: Dict[str, int] = {}
    items_by_id: Dict[str, Dict[str, Any]] = {}
    for rank, item in enumerate(vector_results):
        mid = str(item.get("id") or "")
        if not mid or mid in vec_rank:
            continue
        vec_rank[mid] = rank
        items_by_id[mid] = dict(item)

    lex_rank: Dict[str, int] = {}
    lex_meta: Dict[str, Tuple[float, int, bool]] = {}
    added = 0
    for rank, (lscore, mid, item, matched) in enumerate(lex_top):
        lex_rank[mid] = rank
        text_low = _memory_text(item).lower()
        has_tech_match = any(_is_technical_term(t) and t in text_low for t in terms)
        lex_meta[mid] = (lscore, matched, has_tech_match)
        if mid not in items_by_id:
            clone = dict(item)
            # Assign conservative synthetic score only when missing from vector results
            # so downstream sorting uses RRF cleanly without masking true vector highs.
            clone.setdefault("score", round(min(0.74, 0.50 + 0.04 * matched), 6))
            items_by_id[mid] = clone
            added += 1

    fused: List[Tuple[float, float, Dict[str, Any]]] = []
    for mid, item in items_by_id.items():
        rrf = 0.0
        if mid in vec_rank:
            rrf += 1.0 / (60.0 + vec_rank[mid] + 1)
        if mid in lex_rank:
            w = lexical_weight
            if lex_meta[mid][2]:
                # Exact symbol / path / error-code hits deserve to outrank
                # semantic-only hits that contain none of the requested identifiers.
                w += 0.30
            rrf += w / (60.0 + lex_rank[mid] + 1)
        vscore = float(item.get("score") or 0.0)
        item["_rrf_score"] = round(rrf, 6)
        if mid in lex_meta:
            item["_lex_hits"] = lex_meta[mid][1]
        fused.append((rrf, vscore, item))

    fused.sort(key=lambda t: (t[0], t[1]), reverse=True)
    return [t[2] for t in fused], added


def reflect_memories(
    items: Sequence[Dict[str, Any]],
    *,
    user_id: Optional[str] = None,
    app_id: Optional[str] = None,
    min_cluster: int = 2,
    similarity: float = 0.42,
    limit: int = 12,
    hidden_ids: Optional[Set[str]] = None,
) -> Dict[str, Any]:
    """Deterministically cluster recurring learnings/errors into mental-model rules.

    Zero LLM calls: uses token Jaccard clustering inside (user_id, app_id).
    """
    hidden = hidden_ids or set()
    min_cluster = max(2, min(10, int(min_cluster or 2)))
    limit = max(1, min(50, int(limit or 12)))
    threshold = max(0.25, min(0.95, float(similarity or 0.42)))

    scoped: List[Dict[str, Any]] = []
    for item in items:
        if not isinstance(item, dict):
            continue
        mid = str(item.get("id") or "")
        if not mid or mid in hidden:
            continue
        if user_id and _memory_scope(item, "user_id") != user_id:
            continue
        if app_id and _memory_scope(item, "app_id") != app_id:
            continue
        md = item.get("metadata") if isinstance(item.get("metadata"), dict) else {}
        kind = str(md.get("kind") or md.get("type") or "record")
        if kind not in _REFLECT_KINDS:
            continue
        text = _memory_text(item)
        if len(text) < 28:
            continue
        scoped.append(item)

    # Greedy single-pass clustering ordered newest-first for crisp representative rules.
    scoped.sort(key=lambda x: str(x.get("updated_at") or x.get("created_at") or ""), reverse=True)
    clusters: List[List[Tuple[Dict[str, Any], Set[str]]]] = []
    for item in scoped[:1200]:
        toks = {t for t in _token_set(_memory_text(item)) if t not in _STOPWORDS_HYBRID}
        if len(toks) < 3:
            continue
        placed = False
        for cluster in clusters:
            rep_toks = cluster[0][1]
            inter = len(toks & rep_toks)
            union = len(toks | rep_toks)
            if union and (inter / union) >= threshold:
                cluster.append((item, toks))
                placed = True
                break
        if not placed:
            clusters.append([(item, toks)])

    observations: List[Dict[str, Any]] = []
    for cluster in clusters:
        if len(cluster) < min_cluster:
            continue
        rep_item = cluster[0][0]
        rep_md = rep_item.get("metadata") if isinstance(rep_item.get("metadata"), dict) else {}
        term_counts: Counter = Counter()
        for _, toks in cluster:
            term_counts.update(toks)
        shared_terms = [t for t, c in term_counts.most_common(6) if c >= min(2, len(cluster))]
        observations.append(
            {
                "kind": str(rep_md.get("kind") or rep_md.get("type") or "project_learning"),
                "app_id": _memory_scope(rep_item, "app_id") or None,
                "frequency": len(cluster),
                "confidence": round(min(0.98, 0.50 + 0.10 * len(cluster)), 2),
                "rule": _clip(_memory_text(rep_item), 240),
                "keywords": shared_terms,
                "memory_ids": [str(it.get("id")) for it, _ in cluster[:12]],
            }
        )
    observations.sort(key=lambda o: (o["frequency"], o["confidence"]), reverse=True)
    return {
        "considered": len(scoped),
        "clusters_total": len(clusters),
        "observations": observations[:limit],
        "llm_calls": 0,
    }
