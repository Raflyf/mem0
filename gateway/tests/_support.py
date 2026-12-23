"""Shared fixtures for the gateway test suite.

The tests never talk to the real VPS.  They set a dummy master key, force the
SQLite extension store, and monkeypatch the upstream HTTP call with an
in-memory fake so every route can be exercised deterministically.
"""
from __future__ import annotations

import os
import sys
import tempfile
import uuid
from pathlib import Path
from typing import Any, Dict, List

GATEWAY_DIR = Path(__file__).resolve().parents[1]
if str(GATEWAY_DIR) not in sys.path:
    sys.path.insert(0, str(GATEWAY_DIR))

TMP_DIR = Path(tempfile.mkdtemp(prefix="mem0-gateway-tests-"))
os.environ["MEM0_SERVER_API_KEY"] = "test-master-key"
os.environ["MEM0_UPSTREAM_URL"] = "http://127.0.0.1:9"
os.environ["MEM0_HISTORY_DB_PATH"] = str(TMP_DIR / "history.db")
os.environ["MEM0_EXT_DB_PATH"] = str(TMP_DIR / "ext.db")
os.environ["MEM0_DB_DSN"] = ""
os.environ["MEM0_EMBED_URL"] = ""
os.environ["MEM0_DREAMING_ENABLED"] = "false"
os.environ["MEM0_READ_CACHE_TTL"] = "1"
os.environ["MEM0_PROFILE_CACHE_TTL"] = "1"

MASTER_KEY = os.environ["MEM0_SERVER_API_KEY"]
AUTH = {"Authorization": f"Token {MASTER_KEY}"}


def new_store(prefix: str = "store"):
    from mem0_ext.storage import ExtensionStore

    return ExtensionStore("", sqlite_path=str(TMP_DIR / f"{prefix}-{uuid.uuid4().hex[:8]}.db"))


def memory(
    memory_id: str,
    text: str,
    *,
    user_id: str = "rafly",
    app_id: str = "rafly-workspace",
    kind: str = "record",
    agent_id: str = "opencode",
    updated_at: str = "2026-12-20T10:00:00+00:00",
    metadata: Dict[str, Any] | None = None,
) -> Dict[str, Any]:
    md = {"app_id": app_id, "kind": kind, **(metadata or {})}
    return {
        "id": memory_id,
        "memory": text,
        "user_id": user_id,
        "agent_id": agent_id,
        "run_id": app_id,
        "metadata": md,
        "created_at": updated_at,
        "updated_at": updated_at,
    }


def sample_memories() -> List[Dict[str, Any]]:
    return [
        memory(
            "11111111-1111-1111-1111-111111111111",
            "User prefers Indonesian answers with no emojis.",
            kind="project_learning",
            metadata={"profile_section": "static"},
            updated_at="2026-12-19T09:00:00+00:00",
        ),
        memory(
            "22222222-2222-2222-2222-222222222222",
            "Decision: keep the Mem0 gateway read-model on Postgres.",
            kind="decision",
            updated_at="2026-12-18T09:00:00+00:00",
        ),
        memory(
            "33333333-3333-3333-3333-333333333333",
            "Fixed the ghost button text color bug in the desktop UI.",
            kind="error_resolution",
            updated_at="2026-12-21T09:00:00+00:00",
        ),
        memory(
            "44444444-4444-4444-4444-444444444444",
            "Session summary: finished gateway scoped keys and audit log.",
            kind="session_summary",
            updated_at="2026-12-22T09:00:00+00:00",
        ),
        memory(
            "55555555-5555-5555-5555-555555555555",
            "Video studio render pipeline uses Remotion with one worker.",
            app_id="video-studio",
            kind="implementation",
            updated_at="2026-12-17T09:00:00+00:00",
        ),
        memory(
            "66666666-6666-6666-6666-666666666666",
            "User prefers Indonesian answers with no emojis.",
            kind="project_learning",
            updated_at="2026-12-23T09:00:00+00:00",
        ),
    ]


class FakeUpstream:
    """Minimal in-memory stand-in for the official Mem0 REST server."""

    def __init__(self, items: List[Dict[str, Any]] | None = None):
        self.items = [dict(item) for item in (items or sample_memories())]
        self.deleted: List[str] = []
        self.calls: List[str] = []

    def items_for(self, clause: Dict[str, Any] | None) -> List[Dict[str, Any]]:
        if not clause:
            return list(self.items)
        out = []
        for item in self.items:
            md = item.get("metadata") or {}
            ok = True
            for key, value in clause.items():
                if key in ("AND", "OR", "NOT", "metadata"):
                    continue
                actual = item.get(key) or md.get(key)
                if actual is None or str(actual) != str(value):
                    ok = False
                    break
            if ok:
                out.append(item)
        return out

    def __call__(self, method: str, path: str, *, params=None, json_body=None, timeout=None):
        from fastapi import HTTPException

        method = method.upper()
        self.calls.append(f"{method} {path}")
        if method == "GET" and path in ("/memories", "/memories/"):
            return {"results": [dict(item) for item in self.items]}
        if method == "POST" and path.rstrip("/") == "/search":
            body = json_body or {}
            query = str(body.get("query") or "").strip().lower()
            clause = body.get("filters") if isinstance(body.get("filters"), dict) else None
            out = []
            for item in self.items_for(clause):
                text = str(item.get("memory") or "").lower()
                score = 0.92 if query and query in text else 0.55
                row = dict(item)
                row["score"] = score
                out.append(row)
            return {"results": out}
        if method == "GET" and path.startswith("/memories/"):
            mid = path.rstrip("/").rsplit("/", 1)[-1]
            for item in self.items:
                if str(item.get("id")) == mid:
                    return dict(item)
            raise HTTPException(status_code=404, detail="Memory not found")
        if method == "DELETE" and path.startswith("/memories/"):
            mid = path.rstrip("/").rsplit("/", 1)[-1]
            self.deleted.append(mid)
            self.items = [item for item in self.items if str(item.get("id")) != mid]
            return {"message": "Memory deleted successfully"}
        if method == "PUT" and path.startswith("/memories/"):
            mid = path.rstrip("/").rsplit("/", 1)[-1]
            body = json_body or {}
            for item in self.items:
                if str(item.get("id")) == mid:
                    if body.get("text"):
                        item["memory"] = body["text"]
                    if isinstance(body.get("metadata"), dict):
                        item["metadata"] = {**(item.get("metadata") or {}), **body["metadata"]}
                    return dict(item)
            raise HTTPException(status_code=404, detail="Memory not found")
        if method == "POST" and path.rstrip("/") == "/memories":
            body = json_body or {}
            messages = body.get("messages") or []
            text = " ".join(str(m.get("content") or "") for m in messages if isinstance(m, dict))
            new_item = memory(
                str(uuid.uuid4()),
                text or "empty",
                user_id=str(body.get("user_id") or "rafly"),
                app_id=str((body.get("metadata") or {}).get("app_id") or "rafly-workspace"),
                kind=str((body.get("metadata") or {}).get("kind") or "record"),
            )
            self.items.append(new_item)
            return {"results": [new_item]}
        if method == "GET" and path.startswith("/entities/"):
            return {}
        if method == "DELETE" and path.startswith("/entities/"):
            return {"message": "Entity deleted"}
        if method == "GET" and path.rstrip("/") == "/configure":
            raise HTTPException(status_code=502, detail="fake upstream has no configure")
        raise HTTPException(status_code=500, detail=f"fake upstream: unexpected {method} {path}")


def install_fake_upstream(server_module, fake: FakeUpstream) -> FakeUpstream:
    server_module._upstream = fake
    server_module._invalidate_read_cache()
    server_module._invalidate_config_summary()
    return fake


def make_client():
    from fastapi.testclient import TestClient
    import server

    return TestClient(server.app)
