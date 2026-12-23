"""Scoped API keys and request principals for the extended gateway.

The environment ``MEM0_SERVER_API_KEY`` remains the unrestricted master key so
existing plugins keep working.  Additional hashed keys can be issued with
least-privilege scopes and optional user/app restrictions.
"""
from __future__ import annotations

import hashlib
import hmac
import logging
import secrets
import threading
import time
from datetime import datetime, timedelta, timezone
from typing import Any, Dict, List, Optional

from . import config
from .intelligence import audit
from .storage import ExtensionStore, jdump, jload, new_id, now_iso

LOG = logging.getLogger("mem0_ext.security")


def hash_token(token: str) -> str:
    return hashlib.sha256(token.encode("utf-8")).hexdigest()


def master_principal() -> Dict[str, Any]:
    return {
        "id": "master",
        "name": "gateway-master",
        "scopes": ["*"],
        "user_id": None,
        "app_id": None,
        "master": True,
        "key_id": None,
    }


def has_scope(principal: Dict[str, Any], scope: str) -> bool:
    if principal.get("master"):
        return True
    scopes = {str(x).lower() for x in (principal.get("scopes") or [])}
    return "*" in scopes or "admin" in scopes or scope.lower() in scopes


def _parse_dt(value: Any) -> Optional[datetime]:
    if not value:
        return None
    raw = str(value).strip()
    if raw.endswith("Z"):
        raw = raw[:-1] + "+00:00"
    try:
        dt = datetime.fromisoformat(raw)
    except ValueError:
        return None
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=timezone.utc)
    return dt.astimezone(timezone.utc)


class KeyService:
    CACHE_TTL = 15.0
    TOUCH_INTERVAL = 300.0

    def __init__(self, store: ExtensionStore, master_token: str):
        self.store = store
        self.master_token = master_token
        self._cache: Dict[str, Dict[str, Any]] = {}
        self._lock = threading.Lock()

    def authenticate(self, token: str) -> Optional[Dict[str, Any]]:
        if not token or not self.master_token:
            return None
        if hmac.compare_digest(
            token.encode("utf-8", errors="strict"),
            self.master_token.encode("utf-8", errors="strict"),
        ):
            return master_principal()
        digest = hash_token(token)
        now = time.monotonic()
        touch_key_id: Optional[str] = None
        cached_principal: Optional[Dict[str, Any]] = None
        with self._lock:
            cached = self._cache.get(digest)
            if cached and (now - cached["fetched_at"]) < self.CACHE_TTL:
                cached_principal = dict(cached["principal"])
                if now - cached.get("touched_at", 0.0) >= self.TOUCH_INTERVAL:
                    touch_key_id = cached["key_id"]
                    cached["touched_at"] = now
        if cached_principal is not None:
            if touch_key_id:
                self._touch(touch_key_id)
            return cached_principal
        row = self.store.query_one(
            "SELECT id, name, scopes, user_id, app_id, expires_at, revoked_at, last_used_at "
            "FROM {p}scoped_keys WHERE key_hash = ?",
            (digest,),
        )
        if not row or row.get("revoked_at"):
            return None
        expires = _parse_dt(row.get("expires_at"))
        if expires and expires <= datetime.now(timezone.utc):
            return None
        scopes = jload(row.get("scopes"), []) or []
        if not isinstance(scopes, list):
            scopes = []
        principal = {
            "id": str(row.get("id")),
            "name": str(row.get("name") or "scoped-key"),
            "scopes": [str(s) for s in scopes],
            "user_id": row.get("user_id"),
            "app_id": row.get("app_id"),
            "master": False,
            "key_id": str(row.get("id")),
        }
        with self._lock:
            if len(self._cache) >= 512:
                expired = [
                    k for k, v in self._cache.items() if (now - v["fetched_at"]) >= self.CACHE_TTL
                ]
                for k in expired:
                    self._cache.pop(k, None)
            self._cache[digest] = {
                "principal": principal,
                "fetched_at": now,
                "touched_at": now,
                "key_id": str(row.get("id")),
            }
        self._touch(str(row.get("id")))
        return dict(principal)

    def _touch(self, key_id: str) -> None:
        try:
            self.store.execute(
                "UPDATE {p}scoped_keys SET last_used_at = ? WHERE id = ?",
                (now_iso(), key_id),
            )
        except Exception:
            pass

    def create_key(
        self,
        *,
        name: str,
        scopes: List[str],
        user_id: Optional[str] = None,
        app_id: Optional[str] = None,
        expires_in_days: Optional[int] = None,
        actor: str = "master",
    ) -> Dict[str, Any]:
        name = str(name or "").strip()
        if not name or len(name) > 120:
            raise ValueError("name is required and must be <= 120 characters")
        cleaned: List[str] = []
        for raw in scopes or []:
            value = str(raw or "").strip().lower()
            if value not in config.ALLOWED_SCOPES:
                raise ValueError(f"unsupported scope: {value or '(empty)'}")
            if value not in cleaned:
                cleaned.append(value)
        if not cleaned:
            raise ValueError("at least one scope is required")
        # 'admin' grants all scopes via has_scope(); tenant isolation is still
        # enforced by user_id/app_id checks in the gateway routes.
        expires_at = None
        if expires_in_days is not None:
            try:
                days = int(expires_in_days)
            except (TypeError, ValueError):
                raise ValueError("expires_in_days must be an integer")
            if days < 1 or days > 3650:
                raise ValueError("expires_in_days must be between 1 and 3650")
            expires_at = (datetime.now(timezone.utc) + timedelta(days=days)).isoformat(timespec="seconds")
        token = "m0k_" + secrets.token_urlsafe(32)
        key_id = new_id("key")
        created = now_iso()
        self.store.execute(
            "INSERT INTO {p}scoped_keys (id, key_hash, name, scopes, user_id, app_id, created_at, expires_at, revoked_at, last_used_at) "
            "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            (
                key_id,
                hash_token(token),
                name,
                jdump(cleaned),
                (str(user_id).strip() if user_id else None),
                (str(app_id).strip() if app_id else None),
                created,
                expires_at,
                None,
                None,
            ),
        )
        audit(self.store, actor, "create_key", key_id, {"name": name, "scopes": cleaned, "user_id": user_id, "app_id": app_id})
        return {
            "id": key_id,
            "name": name,
            "token": token,
            "scopes": cleaned,
            "user_id": user_id,
            "app_id": app_id,
            "created_at": created,
            "expires_at": expires_at,
            "notice": "Store this token now; it is never shown again.",
        }

    def list_keys(self, *, include_revoked: bool = False) -> List[Dict[str, Any]]:
        where = "" if include_revoked else "WHERE revoked_at IS NULL"
        rows = self.store.query(
            f"SELECT id, name, scopes, user_id, app_id, created_at, expires_at, revoked_at, last_used_at "
            f"FROM {{p}}scoped_keys {where} ORDER BY created_at DESC"
        )
        for row in rows:
            row["scopes"] = jload(row.get("scopes"), []) or []
        return rows

    def revoke_key(self, key_id: str, actor: str = "master") -> bool:
        row = self.store.query_one(
            "SELECT id, revoked_at FROM {p}scoped_keys WHERE id = ?", (key_id,)
        )
        if not row:
            return False
        if not row.get("revoked_at"):
            self.store.execute(
                "UPDATE {p}scoped_keys SET revoked_at = ? WHERE id = ?", (now_iso(), key_id)
            )
            audit(self.store, actor, "revoke_key", key_id, {})
        with self._lock:
            for digest, cached in list(self._cache.items()):
                if cached.get("key_id") == key_id:
                    self._cache.pop(digest, None)
        return True
