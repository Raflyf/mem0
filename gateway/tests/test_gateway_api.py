"""End-to-end route tests against an in-memory fake upstream."""
from __future__ import annotations

import unittest

from . import _support


class GatewayApiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        import server

        cls.server = server
        cls.client = _support.make_client()

    def setUp(self) -> None:
        self.fake = _support.install_fake_upstream(self.server, _support.FakeUpstream())
        self.server._keys._cache.clear()
        for table in (
            "context_entries",
            "scoped_keys",
            "audit_log",
            "relations",
            "review_queue",
            "forget_previews",
            "documents",
            "document_chunks",
            "profile_summaries",
        ):
            self.server._ext_store.execute(f"DELETE FROM {table}")
        self.server._invalidate_read_cache()

    # ------------------------------------------------------------------ basic
    def test_health_exposes_features_and_storage(self) -> None:
        res = self.client.get("/health")
        self.assertEqual(res.status_code, 200)
        body = res.json()
        for feature in ("read_model", "profile", "documents", "scoped_keys", "audit", "dreaming"):
            self.assertIn(feature, body["features"])
        self.assertEqual(body["storage"]["extension_backend"], "sqlite")
        self.assertIn("enabled", body["read_model"])
        self.assertIn("source", body["read_model"])

    def test_list_memories_paginates_beyond_upstream_cap(self) -> None:
        res = self.client.get("/v1/memories/", params={"page_size": 2, "page": 2}, headers=_support.AUTH)
        self.assertEqual(res.status_code, 200)
        large = self.client.get("/v1/memories/", params={"page_size": 500, "page": 1}, headers=_support.AUTH)
        self.assertEqual(large.status_code, 200)
        self.assertEqual(large.json()["count"], large.json()["total"])
        self.assertIsNone(large.json()["next"])
        body = res.json()
        self.assertEqual(body["total"], 6)
        self.assertEqual(body["count"], 2)
        self.assertEqual(body["previous"], 1)
        self.assertEqual(body["next"], 3)

    def test_list_memories_filters_by_app(self) -> None:
        res = self.client.get(
            "/v1/memories/",
            params={"app_id": "video-studio", "limit": 50},
            headers=_support.AUTH,
        )
        body = res.json()
        self.assertEqual(body["total"], 1)
        self.assertEqual(body["results"][0]["id"], "55555555-5555-5555-5555-555555555555")

    def test_list_memories_rejects_bad_sort(self) -> None:
        res = self.client.get("/v1/memories/", params={"sort": "score:desc"}, headers=_support.AUTH)
        self.assertEqual(res.status_code, 400)

    # ----------------------------------------------------------------- search
    def test_search_enrichment_dedupes_and_reports_timing(self) -> None:
        res = self.client.post(
            "/v1/memories/search/",
            json={"query": "Indonesian", "top_k": 10},
            headers=_support.AUTH,
        )
        self.assertEqual(res.status_code, 200)
        body = res.json()
        self.assertGreaterEqual(body["count"], 1)
        self.assertGreaterEqual(body["duplicates_removed"], 1)
        self.assertIn("search_time_ms", body)
        texts = [item["memory"] for item in body["results"]]
        self.assertEqual(len(texts), len(set(texts)))

    def test_search_truncates_with_max_chars(self) -> None:
        res = self.client.post(
            "/v1/memories/search/",
            json={"query": "Indonesian", "top_k": 5, "max_chars": 20, "compact": True},
            headers=_support.AUTH,
        )
        body = res.json()
        self.assertTrue(body["results"])
        self.assertTrue(all(len(item["memory"]) <= 20 for item in body["results"]))

    def test_search_maps_upstream_outage_to_503(self) -> None:
        from fastapi import HTTPException

        def broken(*args, **kwargs):
            raise HTTPException(status_code=502, detail="upstream down")

        self.server._upstream = broken
        res = self.client.post(
            "/v1/memories/search/",
            json={"query": "anything"},
            headers=_support.AUTH,
        )
        self.assertEqual(res.status_code, 503)
        self.assertEqual(res.headers.get("retry-after"), "5")

    def test_search_requires_query(self) -> None:
        res = self.client.post("/v1/memories/search/", json={}, headers=_support.AUTH)
        self.assertEqual(res.status_code, 200)
        self.assertEqual(res.json()["count"], 0)

    def test_search_rejects_bad_mode(self) -> None:
        res = self.client.post(
            "/v1/memories/search/",
            json={"query": "x", "search_mode": "magic"},
            headers=_support.AUTH,
        )
        self.assertEqual(res.status_code, 400)

    # ---------------------------------------------------------------- context
    def test_context_org_and_scope_roundtrip(self) -> None:
        res = self.client.put("/v1/context/org/", json={"text": "Org rules: be concise."}, headers=_support.AUTH)
        self.assertEqual(res.status_code, 200)
        res = self.client.put(
            "/v1/context/scope/",
            json={"user_id": "rafly", "app_id": "rafly-workspace", "text": "Project uses FastAPI."},
            headers=_support.AUTH,
        )
        self.assertEqual(res.status_code, 200)
        body = self.client.get("/v1/context/", headers=_support.AUTH).json()
        self.assertEqual(body["org"]["text"], "Org rules: be concise.")
        self.assertEqual(body["scopes"][0]["text"], "Project uses FastAPI.")
        res = self.client.delete(
            "/v1/context/scope/",
            params={"user_id": "rafly", "app_id": "rafly-workspace"},
            headers=_support.AUTH,
        )
        self.assertEqual(res.json()["deleted"], 1)

    # ---------------------------------------------------------------- profile
    def test_profile_endpoint_builds_buckets(self) -> None:
        res = self.client.post(
            "/v1/profile/",
            json={"user_id": "rafly", "app_id": "rafly-workspace", "buckets": ["preferences", "fixes"]},
            headers=_support.AUTH,
        )
        self.assertEqual(res.status_code, 200)
        body = res.json()
        self.assertIn("profile", body)
        self.assertIn("preferences", body["profile"]["buckets"])
        self.assertFalse(body["cached"])
        cached = self.client.post(
            "/v1/profile/",
            json={"user_id": "rafly", "app_id": "rafly-workspace", "buckets": ["preferences", "fixes"]},
            headers=_support.AUTH,
        ).json()
        self.assertTrue(cached["cached"])

    # -------------------------------------------------------------- documents
    def test_document_lifecycle_and_chunk_search(self) -> None:
        content = "# Gateway\n\nThe gateway reads Postgres directly.\n\n## Search\n\nSearch enriches results."
        created = self.client.post(
            "/v1/documents/",
            json={"title": "gateway.md", "content": content, "user_id": "rafly", "app_id": "rafly-workspace"},
            headers=_support.AUTH,
        )
        self.assertEqual(created.status_code, 200)
        doc = created.json()
        self.assertGreaterEqual(doc["chunk_count"], 1)
        self.assertEqual(doc["status"], "ready_lexical")

        listed = self.client.get("/v1/documents/", headers=_support.AUTH).json()
        self.assertEqual(listed["total"], 1)

        found = self.client.post(
            "/v1/documents/search/",
            json={"query": "Postgres gateway", "top_k": 3},
            headers=_support.AUTH,
        )
        self.assertEqual(found.status_code, 200)
        self.assertTrue(found.json()["results"])

        detail = self.client.get(f"/v1/documents/{doc['doc_id']}/", headers=_support.AUTH)
        self.assertEqual(detail.status_code, 200)
        self.assertEqual(detail.json()["doc_id"], doc["doc_id"])

        deleted = self.client.delete(f"/v1/documents/{doc['doc_id']}/", headers=_support.AUTH)
        self.assertEqual(deleted.status_code, 200)
        self.assertEqual(self.client.get("/v1/documents/", headers=_support.AUTH).json()["total"], 0)

    def test_document_rejects_empty_content(self) -> None:
        res = self.client.post("/v1/documents/", json={"content": "   "}, headers=_support.AUTH)
        self.assertEqual(res.status_code, 400)

    # ------------------------------------------------------- relations/review
    def test_add_creates_relation_and_review_can_be_declined(self) -> None:
        res = self.client.post(
            "/v1/memories/",
            json={
                "messages": [{"role": "user", "content": "User prefers Indonesian answers with no emojis."}],
                "user_id": "rafly",
                "app_id": "rafly-workspace",
                "infer": False,
            },
            headers=_support.AUTH,
        )
        self.assertEqual(res.status_code, 200)
        self.assertEqual(res.json()["status"], "SUCCEEDED")

        relations = self.client.get("/v1/relations/", headers=_support.AUTH).json()
        self.assertGreaterEqual(relations["total"], 1)
        review = self.client.get("/v1/review/", headers=_support.AUTH).json()
        self.assertGreaterEqual(review["total"], 1)
        review_id = review["results"][0]["id"]
        decided = self.client.post(
            f"/v1/review/{review_id}/", json={"action": "decline"}, headers=_support.AUTH
        )
        self.assertEqual(decided.status_code, 200)
        self.assertEqual(decided.json()["status"], "declined")

    def test_graph_returns_nodes(self) -> None:
        body = self.client.get("/v1/graph/", headers=_support.AUTH).json()
        self.assertGreater(body["node_count"], 0)
        self.assertEqual(body["node_count"], len(body["nodes"]))
        self.assertEqual(body["node_count"], len({n["id"] for n in body["nodes"]}))
        self.assertIn("implicit_edges", body)
        self.assertIn("degree", body["nodes"][0])
        # The sample fixture has two identical memories; the SQLite fallback
        # lexical similarity must link them with an implicit edge.
        self.assertGreaterEqual(body["implicit_edges"], 1)
        similar = [e for e in body["edges"] if e["relation"] == "similar"]
        self.assertTrue(similar)
        self.assertTrue(all(e["implicit"] for e in similar))
        pairs = [(min(e["source"], e["target"]), max(e["source"], e["target"])) for e in body["edges"]]
        self.assertEqual(len(pairs), len(set(pairs)))

        explicit_only = self.client.get(
            "/v1/graph/", params={"include_implicit": "false"}, headers=_support.AUTH
        ).json()
        self.assertEqual(explicit_only["implicit_edges"], 0)
        self.assertTrue(all(not e["implicit"] for e in explicit_only["edges"]))

        doubled = self.client.get(
            "/v1/graph/?include_implicit=true&include_implicit=true", headers=_support.AUTH
        )
        self.assertEqual(doubled.status_code, 200)

        # limit=0 requests ALL memories (up to GRAPH_MAX_NODES_ALL) with truncated=False.
        all_resp = self.client.get("/v1/graph/", params={"limit": 0}, headers=_support.AUTH)
        self.assertEqual(all_resp.status_code, 200)
        all_body = all_resp.json()
        self.assertEqual(all_body["node_count"], body["node_count"])
        self.assertFalse(all_body["truncated"])

        one_resp = self.client.get("/v1/graph/", params={"limit": 1}, headers=_support.AUTH)
        self.assertEqual(one_resp.status_code, 200)
        one_body = one_resp.json()
        self.assertEqual(one_body["node_count"], 1)
        if body["node_count"] > 1:
            self.assertTrue(one_body["truncated"])

    # ---------------------------------------------------------------- forget
    def test_forget_preview_then_execute(self) -> None:
        preview = self.client.post(
            "/v1/forget/preview/",
            json={"query": "Indonesian", "user_id": "rafly", "app_id": "rafly-workspace"},
            headers=_support.AUTH,
        )
        self.assertEqual(preview.status_code, 200)
        body = preview.json()
        self.assertTrue(body["dry_run"])
        self.assertGreaterEqual(body["count"], 1)
        token = body["token"]

        bad = self.client.post("/v1/forget/execute/", json={"token": token}, headers=_support.AUTH)
        self.assertEqual(bad.status_code, 400)

        executed = self.client.post(
            "/v1/forget/execute/",
            json={"token": token, "confirm": True},
            headers=_support.AUTH,
        )
        self.assertEqual(executed.status_code, 200)
        result = executed.json()
        self.assertGreaterEqual(result["deleted"], 1)
        self.assertTrue(self.fake.deleted)

        replay = self.client.post(
            "/v1/forget/execute/",
            json={"token": token, "confirm": True},
            headers=_support.AUTH,
        )
        self.assertEqual(replay.status_code, 409)

    # ----------------------------------------------------------- scoped keys
    def test_scoped_key_limits_reads_and_blocks_writes(self) -> None:
        created = self.client.post(
            "/v1/access/keys/",
            json={
                "name": "read-project",
                "scopes": ["read"],
                "user_id": "rafly",
                "app_id": "rafly-workspace",
            },
            headers=_support.AUTH,
        )
        self.assertEqual(created.status_code, 200)
        token = created.json()["token"]
        headers = {"Authorization": f"Token {token}"}

        listed = self.client.get("/v1/memories/", headers=headers)
        self.assertEqual(listed.status_code, 200)
        self.assertEqual(listed.json()["total"], 5)
        for item in listed.json()["results"]:
            self.assertEqual(item["metadata"]["app_id"], "rafly-workspace")

        search = self.client.post(
            "/v1/memories/search/",
            json={"query": "Indonesian", "top_k": 10},
            headers=headers,
        )
        self.assertEqual(search.status_code, 200)
        for item in search.json()["results"]:
            self.assertEqual(item["metadata"]["app_id"], "rafly-workspace")

        write = self.client.post(
            "/v1/memories/",
            json={"messages": [{"role": "user", "content": "x"}], "user_id": "rafly", "infer": False},
            headers=headers,
        )
        self.assertEqual(write.status_code, 403)

        other_app = self.client.get(
            "/v1/memories/", params={"app_id": "video-studio"}, headers=headers
        )
        self.assertEqual(other_app.status_code, 403)

        admin = self.client.post(
            "/v1/access/keys/", json={"name": "x", "scopes": ["read"]}, headers=headers
        )
        self.assertEqual(admin.status_code, 403)

    def test_revoked_scoped_key_is_rejected(self) -> None:
        created = self.client.post(
            "/v1/access/keys/", json={"name": "temp", "scopes": ["read"]}, headers=_support.AUTH
        ).json()
        headers = {"Authorization": f"Token {created['token']}"}
        self.assertEqual(self.client.get("/v1/memories/", headers=headers).status_code, 200)
        revoked = self.client.delete(f"/v1/access/keys/{created['id']}/", headers=_support.AUTH)
        self.assertEqual(revoked.status_code, 200)
        self.assertEqual(self.client.get("/v1/memories/", headers=headers).status_code, 401)

    def test_audit_log_is_master_only(self) -> None:
        created = self.client.post(
            "/v1/access/keys/", json={"name": "reader", "scopes": ["read"]}, headers=_support.AUTH
        ).json()
        headers = {"Authorization": f"Token {created['token']}"}
        self.assertEqual(self.client.get("/v1/audit/", headers=headers).status_code, 403)
        body = self.client.get("/v1/audit/", headers=_support.AUTH).json()
        self.assertTrue(body["results"])
        self.assertTrue(any(row["action"] == "create_key" for row in body["results"]))

    # ---------------------------------------------------------------- auth
    def test_missing_or_bad_token_is_rejected(self) -> None:
        self.assertEqual(self.client.get("/v1/memories/").status_code, 401)
        bad = {"Authorization": "Token nope"}
        self.assertEqual(self.client.get("/v1/memories/", headers=bad).status_code, 401)

    def test_scoped_key_cannot_mass_delete_other_user_or_read_admin_logs(self) -> None:
        alice_key = self.client.post(
            "/v1/access/keys/",
            json={"name": "alice-del", "scopes": ["read", "delete"], "user_id": "alice"},
            headers=_support.AUTH,
        ).json()
        headers = {"Authorization": f"Token {alice_key['token']}"}
        self.assertEqual(
            self.client.delete("/v1/memories/", params={"user_id": "bob"}, headers=headers).status_code,
            403,
        )
        self.assertEqual(
            self.client.delete("/v1/memories/", params={"agent_id": "opencode"}, headers=headers).status_code,
            200,
        )
        # No cross-user delete ran via upstream bulk DELETE /memories.
        self.assertEqual(self.fake.deleted, [])
        self.assertEqual(self.client.get("/v1/requests/", headers=headers).status_code, 403)
        self.assertEqual(self.client.get("/v1/history/", headers=headers).status_code, 403)
        self.assertEqual(self.client.get("/v1/event/sync-missing/", headers=headers).status_code, 404)

    def test_tenant_scoped_admin_cannot_access_global_admin_routes(self) -> None:
        scoped_admin = self.client.post(
            "/v1/access/keys/",
            json={"name": "app-admin", "scopes": ["admin"], "user_id": "rafly", "app_id": "video-studio"},
            headers=_support.AUTH,
        ).json()
        headers = {"Authorization": f"Token {scoped_admin['token']}"}
        self.assertEqual(self.client.put("/v1/context/org/", json={"text": "hijack"}, headers=headers).status_code, 403)
        self.assertEqual(self.client.get("/v1/review/", headers=headers).status_code, 403)
        self.assertEqual(self.client.get("/v1/relations/", headers=headers).status_code, 403)
        self.assertEqual(self.client.get("/v1/dreaming/status/", headers=headers).status_code, 403)
        self.assertEqual(self.client.post("/v1/dreaming/run/", json={"dry_run": True}, headers=headers).status_code, 403)

    def test_invalid_m0k_token_on_compat_search_fails_closed(self) -> None:
        res = self.client.post(
            "/search",
            json={"query": "Indonesian"},
            headers={"Authorization": "Bearer m0k_invalid_revoked"},
        )
        self.assertEqual(res.status_code, 401)

    def test_no_slash_aliases_and_graph_truncated_boundary(self) -> None:
        search = self.client.post(
            "/v1/memories/search",
            json={"query": "Indonesian", "top_k": 5},
            headers=_support.AUTH,
            follow_redirects=False,
        )
        self.assertEqual(search.status_code, 200)
        graph_exact = self.client.get(
            "/v1/graph",
            params={"limit": 6},
            headers=_support.AUTH,
            follow_redirects=False,
        )
        self.assertEqual(graph_exact.status_code, 200)
        self.assertFalse(graph_exact.json()["truncated"])

    def test_path_id_validation_rejects_traversal(self) -> None:
        res = self.client.get("/v1/memories/bad..id/", headers=_support.AUTH)
        self.assertEqual(res.status_code, 400)

    def test_context_build_prompt_does_not_duplicate_caller_when_org_empty(self) -> None:
        from mem0_ext.intelligence import ContextService

        ctx = ContextService(self.server._ext_store)
        ctx.set_scope("u1", "a1", "S" * 1200, actor="tester")
        prompt = ctx.build_prompt("C" * 3500, "u1", "a1")
        self.assertIsNotNone(prompt)
        self.assertEqual(prompt.count("## Caller instructions"), 1)
        self.assertLessEqual(len(prompt), 4000)

    def test_profile_handles_non_numeric_weight(self) -> None:
        from mem0_ext.intelligence import build_profile

        items = [
            {
                "id": "m-weight",
                "memory": "User prefers concise Rust code.",
                "user_id": "rafly",
                "metadata": {"kind": "decision", "profile_section": "static", "profile_weight": "high"},
            }
        ]
        out = build_profile(items, set(), user_id="rafly")
        self.assertEqual(len(out["profile"]["static"]), 1)


if __name__ == "__main__":
    unittest.main()
