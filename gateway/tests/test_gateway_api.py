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


if __name__ == "__main__":
    unittest.main()
