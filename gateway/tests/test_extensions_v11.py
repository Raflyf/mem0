"""Tests for v1.1 zero-LLM-cost upgrades: hybrid RRF, bi-temporal, core memory, reflect."""
from __future__ import annotations

import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path
import sys

_GW = Path(__file__).resolve().parents[1]
if str(_GW) not in sys.path:
    sys.path.insert(0, str(_GW))

from mem0_ext.intelligence import (
    CoreMemoryService,
    RelationService,
    is_valid_at,
    lexical_hybrid_fuse,
    reflect_memories,
)
from mem0_ext.storage import ExtensionStore


class ExtensionsV11Tests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.db = str(Path(self._tmp.name) / "ext.db")
        self.store = ExtensionStore("", sqlite_path=self.db)
        self.relations = RelationService(self.store)
        self.core = CoreMemoryService(self.store, max_total_chars=200)

    def tearDown(self) -> None:
        if getattr(self.store, "_sqlite", None) is not None:
            self.store._sqlite.close()
            self.store._sqlite = None
        self._tmp.cleanup()

    def test_hybrid_rrf_promotes_exact_symbol_hit(self) -> None:
        corpus = [
            {"id": "v1", "memory": "Gateway latency investigation summary for search endpoint", "score": 0.71},
            {"id": "v2", "memory": "Embedding worker queue uses CPU threads on VPS", "score": 0.68},
            {"id": "exact", "memory": "Fix NameError caused by undefined LOCAL_EMBED_TIMEOUT in llm_proxy.py"},
        ]
        # Vector search returned only v1 and v2, missing exact identifier LOCAL_EMBED_TIMEOUT.
        vec = [dict(corpus[0]), dict(corpus[1])]
        fused, added = lexical_hybrid_fuse(vec, corpus, "LOCAL_EMBED_TIMEOUT llm_proxy.py error", overfetch=10)
        self.assertEqual(added, 1)
        ids = [x["id"] for x in fused]
        self.assertIn("exact", ids)
        self.assertEqual(ids[0], "exact")

    def test_bi_temporal_closes_on_confirm_and_reopens_on_undo(self) -> None:
        rel = self.relations._insert_relation(
            "mem_new",
            "mem_old",
            "updates",
            0.91,
            reason="switched config",
            old_text="Use port 8000",
            new_text="Now use port 8443",
        )
        assert rel is not None
        self.relations.set_relation_status(rel["id"], "confirm", "tester")
        old_val = self.relations.get_validity("mem_old", fallback_created_at="2026-01-01T00:00:00+00:00")
        self.assertFalse(old_val["is_current"])
        self.assertEqual(old_val["superseded_by"], "mem_new")
        self.assertIsNotNone(old_val["valid_until"])

        vmap = self.relations.validity_map()
        old_item = {"id": "mem_old", "created_at": "2026-01-01T00:00:00+00:00"}
        self.assertTrue(is_valid_at(old_item, datetime(2026, 2, 1, tzinfo=timezone.utc), vmap))
        self.assertFalse(is_valid_at(old_item, datetime(2099, 1, 1, tzinfo=timezone.utc), vmap))

        self.relations.set_relation_status(rel["id"], "undo", "tester")
        reopened = self.relations.get_validity("mem_old", fallback_created_at="2026-01-01T00:00:00+00:00")
        self.assertTrue(reopened["is_current"])
        self.assertIsNone(reopened["valid_until"])

    def test_core_memory_crud_and_budget_cap(self) -> None:
        created = self.core.set_block("rafly", "rules", "Always run pytest before push.", app_id="mem0")
        self.assertEqual(created["block"], "rules")
        got = self.core.get_block("rafly", "rules", app_id="mem0")
        assert got is not None
        self.assertIn("pytest", got["text"])

        with self.assertRaises(ValueError):
            self.core.set_block("rafly", "rules", "x" * 250, app_id="mem0")
        with self.assertRaises(ValueError):
            self.core.set_block("rafly", "BAD BLOCK!", "hello", app_id="mem0")

        self.assertTrue(self.core.delete_block("rafly", "rules", app_id="mem0"))
        self.assertIsNone(self.core.get_block("rafly", "rules", app_id="mem0"))

    def test_reflect_clusters_recurring_errors_without_llm(self) -> None:
        items = [
            {
                "id": "e1",
                "user_id": "rafly",
                "app_id": "mem0",
                "memory": "PowerShell 5.1 command chaining failed with && syntax error; use semicolon instead",
                "metadata": {"kind": "error_resolution"},
                "created_at": "2026-12-23T10:00:00+00:00",
            },
            {
                "id": "e2",
                "user_id": "rafly",
                "app_id": "mem0",
                "memory": "PowerShell 5.1 chaining failed with && syntax error; replace with semicolon and LASTEXITCODE",
                "metadata": {"kind": "error_resolution"},
                "created_at": "2026-12-23T11:00:00+00:00",
            },
            {
                "id": "e3",
                "user_id": "rafly",
                "app_id": "mem0",
                "memory": "Unique note about font hinting inside Windows titlebars",
                "metadata": {"kind": "project_learning"},
                "created_at": "2026-12-23T12:00:00+00:00",
            },
        ]
        res = reflect_memories(items, user_id="rafly", app_id="mem0", min_cluster=2)
        self.assertEqual(res["llm_calls"], 0)
        self.assertEqual(len(res["observations"]), 1)
        obs = res["observations"][0]
        self.assertEqual(obs["frequency"], 2)
        self.assertIn("e1", obs["memory_ids"])
        self.assertIn("e2", obs["memory_ids"])


if __name__ == "__main__":
    unittest.main()
