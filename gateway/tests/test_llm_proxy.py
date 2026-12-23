"""Unit tests for gateway/llm_proxy.py (mocked upstream, zero live API calls)."""
from __future__ import annotations

import importlib.util
import json
import os
import sys
import unittest
from pathlib import Path
from unittest import mock

_PROXY_PATH = Path(__file__).resolve().parents[1] / "llm_proxy.py"


def _load_proxy():
    os.environ["MEM0_LLM_KEYS"] = "k0-secret,k1-secret"
    os.environ["MEM0_LLM_MODELS"] = "model-a,model-b"
    os.environ["MEM0_LOCAL_EMBED_URL"] = "http://127.0.0.1:18011"
    os.environ["MEM0_LOCAL_EMBED_DIMS"] = "4"
    spec = importlib.util.spec_from_file_location("mem0_llm_proxy_test", _PROXY_PATH)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    return mod


class _FakeResp:
    def __init__(self, status_code: int, body: dict | str):
        self.status_code = status_code
        if isinstance(body, dict):
            self.content = json.dumps(body).encode("utf-8")
            self._json = body
        else:
            self.content = body.encode("utf-8")
            self._json = None
        self.headers = {"content-type": "application/json"}

    def json(self):
        if self._json is None:
            raise ValueError("not json")
        return self._json


class LlmProxyTests(unittest.TestCase):
    def setUp(self) -> None:
        self.mod = _load_proxy()
        self.mod._KEY_COOLDOWN.clear()
        self.mod._MODEL_COOLDOWN.clear()

    def test_sanitize_redacts_api_keys(self) -> None:
        msg = "failed with key k0-secret and k1-secret on upstream"
        cleaned = self.mod._sanitize(msg)
        self.assertNotIn("k0-secret", cleaned)
        self.assertNotIn("k1-secret", cleaned)
        self.assertIn("<key0>", cleaned)
        self.assertIn("<key1>", cleaned)

    def test_health_reports_local_embed_config(self) -> None:
        body = self.mod.health()
        self.assertEqual(body["status"], "ok")
        self.assertEqual(body["keys"], 2)
        self.assertEqual(body["embed_backend"], "local")
        self.assertEqual(body["embed_dims"], 4)

    def test_local_embeddings_rejects_non_string_items(self) -> None:
        resp = self.mod._proxy_local_embeddings({"input": ["ok", 123]})
        self.assertEqual(resp.status_code, 400)

    def test_local_embed_batch_sorts_by_index_and_normalizes(self) -> None:
        # Upstream returns index 1 before index 0; proxy must restore order.
        fake = _FakeResp(
            200,
            {
                "data": [
                    {"index": 1, "embedding": [0.0, 3.0, 4.0, 0.0, 9.0]},
                    {"index": 0, "embedding": [3.0, 4.0, 0.0, 0.0, 9.0]},
                ],
                "usage": {"prompt_tokens": 12},
            },
        )
        with mock.patch.object(self.mod._CLIENT, "post", return_value=fake):
            vecs, tokens = self.mod._post_local_embed_batch([(0, "a"), (1, "b")], 4)
        self.assertEqual(tokens, 12)
        self.assertEqual(len(vecs), 2)
        self.assertAlmostEqual(vecs[0][0], 0.6, places=4)
        self.assertAlmostEqual(vecs[0][1], 0.8, places=4)
        self.assertAlmostEqual(vecs[1][1], 0.6, places=4)
        self.assertAlmostEqual(vecs[1][2], 0.8, places=4)

    def test_chat_rotates_on_429_and_falls_back_on_404(self) -> None:
        calls = []

        def fake_post(url, json=None, headers=None, timeout=None):
            calls.append((json["model"], headers["Authorization"]))
            if json["model"] == "model-a":
                return _FakeResp(404, {"error": {"message": "model not found"}})
            if headers["Authorization"].endswith("k0-secret"):
                return _FakeResp(429, {"error": {"message": "rate limited"}})
            return _FakeResp(200, {"choices": [{"message": {"content": "ok"}}]})

        self.mod._KEY_ROTATION = 0
        with mock.patch.object(self.mod._CLIENT, "post", side_effect=fake_post):
            resp = self.mod._proxy_chat({"model": "model-a", "messages": [{"role": "user", "content": "hi"}]})
        self.assertEqual(resp.status_code, 200)
        self.assertTrue(any(m == "model-b" for m, _ in calls))
        self.assertIn("model-a", self.mod._MODEL_COOLDOWN)

    def test_chat_client_error_sanitizes_secret(self) -> None:
        fake = _FakeResp(400, {"error": {"message": "bad request k0-secret"}})
        with mock.patch.object(self.mod._CLIENT, "post", return_value=fake):
            resp = self.mod._proxy_chat({"model": "model-a", "messages": [{"role": "user", "content": "hi"}]})
        self.assertEqual(resp.status_code, 400)
        text = resp.body.decode("utf-8")
        self.assertNotIn("k0-secret", text)
        self.assertIn("<key0>", text)

    def test_cooldown_dict_prunes_when_large(self) -> None:
        for i in range(270):
            self.mod._MODEL_COOLDOWN[f"stale-{i}"] = 0.0
        self.mod._cool_model("fresh", 60.0)
        self.assertNotIn("stale-0", self.mod._MODEL_COOLDOWN)
        self.assertIn("fresh", self.mod._MODEL_COOLDOWN)

    def test_local_embeddings_queue_end_to_end(self) -> None:
        fake = _FakeResp(
            200,
            {
                "data": [{"index": 0, "embedding": [3.0, 4.0, 0.0, 0.0, 1.0]}],
                "usage": {"prompt_tokens": 5},
            },
        )
        with mock.patch.object(self.mod._CLIENT, "post", return_value=fake):
            resp = self.mod._proxy_local_embeddings({"input": "hello mem0", "dimensions": 4})
        self.assertEqual(resp.status_code, 200)
        body = json.loads(resp.body.decode("utf-8"))
        self.assertEqual(len(body["data"]), 1)
        self.assertAlmostEqual(body["data"][0]["embedding"][0], 0.6, places=4)
        self.assertAlmostEqual(body["data"][0]["embedding"][1], 0.8, places=4)

    def test_local_embeddings_cache_hits_skip_upstream(self) -> None:
        fake = _FakeResp(
            200,
            {"data": [{"index": 0, "embedding": [3.0, 4.0, 0.0, 0.0]}], "usage": {"prompt_tokens": 4}},
        )
        with mock.patch.object(self.mod._CLIENT, "post", return_value=fake) as post_mock:
            r1 = self.mod._proxy_local_embeddings({"input": "cached query", "dimensions": 4})
            r2 = self.mod._proxy_local_embeddings({"input": "cached query", "dimensions": 4})
        self.assertEqual(r1.status_code, 200)
        self.assertEqual(r2.status_code, 200)
        self.assertEqual(post_mock.call_count, 1)
        b1 = json.loads(r1.body.decode("utf-8"))
        b2 = json.loads(r2.body.decode("utf-8"))
        self.assertEqual(b1["data"][0]["embedding"], b2["data"][0]["embedding"])

    def test_gemini_health_does_not_hardcode_dims(self) -> None:
        saved = self.mod.LOCAL_EMBED_URL
        self.mod.LOCAL_EMBED_URL = ""
        try:
            body = self.mod.health()
            self.assertEqual(body["embed_backend"], "gemini")
            self.assertIsNone(body["embed_dims"])
        finally:
            self.mod.LOCAL_EMBED_URL = saved


if __name__ == "__main__":
    unittest.main()
