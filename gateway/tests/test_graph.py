"""Unit tests for the implicit/explicit memory graph builder."""
from __future__ import annotations

import unittest

from . import _support
from mem0_ext.graph import build_graph


class GraphBuilderTests(unittest.TestCase):
    def test_explicit_relations_win_and_declined_is_filtered(self) -> None:
        items = [
            _support.memory("a", "Alpha memory text here", updated_at="2026-12-20T10:00:00+00:00"),
            _support.memory("b", "Beta memory text here", updated_at="2026-12-20T10:01:00+00:00"),
            _support.memory("c", "Gamma memory text here", updated_at="2026-12-20T10:02:00+00:00"),
        ]
        rows = [
            {"id": "rel1", "src_id": "a", "dst_id": "b", "relation": "updates", "status": "approved", "confidence": 0.9},
            {"id": "rel2", "src_id": "b", "dst_id": "c", "relation": "linked", "status": "declined", "confidence": 0.4},
        ]
        body = build_graph(items, relation_rows=rows, include_implicit=False)
        self.assertEqual(body["node_count"], 3)
        self.assertEqual(body["edge_count"], 1)
        self.assertEqual(body["implicit_edges"], 0)
        edge = body["edges"][0]
        self.assertEqual((edge["source"], edge["target"], edge["relation"]), ("a", "b", "updates"))
        self.assertFalse(edge["implicit"])
        self.assertEqual(body["nodes"][0]["degree"], 1)

        with_declined = build_graph(items, relation_rows=rows, include_implicit=False, include_declined=True)
        self.assertEqual(with_declined["edge_count"], 2)

        # Declined explicit link must not be resurrected as an implicit edge.
        similar_items = [
            _support.memory("x", "Exact same text for graph test"),
            _support.memory("y", "Exact same text for graph test"),
        ]
        declined_rows = [
            {"id": "rel3", "src_id": "x", "dst_id": "y", "relation": "linked", "status": "declined", "confidence": 0.4}
        ]
        res = build_graph(similar_items, relation_rows=declined_rows, sim_pairs=[("x", "y", 0.99)], include_implicit=True)
        self.assertEqual(res["edge_count"], 0)
        # Malformed pair tuple shorter than 3 must be ignored without IndexError.
        safe = build_graph(similar_items, sim_pairs=[("x", "y")], include_implicit=True)
        self.assertEqual(safe["edge_count"], 0)

    def test_similar_pairs_respect_threshold_and_per_node_cap(self) -> None:
        items = [
            _support.memory(f"m{i}", f"Unique text for node number {i}", updated_at=f"2026-12-20T10:0{i}:00+00:00")
            for i in range(6)
        ]
        pairs = [
            ("m0", "m1", 0.95),
            ("m0", "m2", 0.90),
            ("m0", "m3", 0.85),
            ("m0", "m5", 0.82),
            ("m1", "m4", 0.80),
            ("m2", "m3", 0.40),
        ]
        body = build_graph(items, sim_pairs=pairs, sim_threshold=0.7)
        similar = [e for e in body["edges"] if e["relation"] == "similar"]
        # Default GRAPH_SIMILAR_PER_NODE=3: m0 keeps top 3 links (m1, m2, m3), skips m5; m1 also links m4.
        self.assertEqual(len(similar), 4)
        self.assertEqual({e["source"] for e in similar} | {e["target"] for e in similar}, {"m0", "m1", "m2", "m3", "m4"})
        for edge in similar:
            self.assertTrue(edge["implicit"])
            self.assertGreaterEqual(edge["confidence"], 0.7)
            self.assertTrue(edge["id"].startswith("imp_"))

        no_threshold_hit = build_graph(items, sim_pairs=pairs, sim_threshold=0.99)
        self.assertEqual(no_threshold_hit["edge_count"], 0)

    def test_implicit_file_and_artifact_mentions_link_without_mutating_node_files(self) -> None:
        items = [
            _support.memory("a", "Fixed NameError in gateway/llm_proxy.py for local embeddings"),
            _support.memory("b", "Tuned cooldown defaults in gateway/llm_proxy.py to 90 seconds"),
            _support.memory("c", "Video #51 (D51KursiKeramatFilm) lighting pass finished"),
            _support.memory("d", "Audio narration synced for D51KursiKeramatFilm scene 4"),
            _support.memory("e", "Unrelated note about config.json generic file"),
            _support.memory("f", "Another note mentioning config.json generic file"),
        ]
        body = build_graph(items, sim_pairs=[], include_implicit=True)
        file_pairs = {
            frozenset((e["source"], e["target"]))
            for e in body["edges"]
            if e["relation"] == "file"
        }
        self.assertIn(frozenset(("a", "b")), file_pairs)
        self.assertIn(frozenset(("c", "d")), file_pairs)
        # Generic filenames like config.json must be ignored so they don't create hairball links.
        self.assertNotIn(frozenset(("e", "f")), file_pairs)
        # node["files"] remains strictly explicit metadata.files (not mutated by mention extraction).
        for node in body["nodes"]:
            self.assertEqual(node["files"], [])

    def test_lexical_fallback_links_identical_memories(self) -> None:
        items = [
            _support.memory("a", "User prefers Indonesian answers with no emojis."),
            _support.memory("b", "User prefers Indonesian answers with no emojis."),
            _support.memory("c", "Completely unrelated database migration note."),
        ]
        body = build_graph(items, sim_pairs=None)
        similar = [e for e in body["edges"] if e["relation"] == "similar"]
        self.assertEqual(len(similar), 1)
        self.assertEqual({similar[0]["source"], similar[0]["target"]}, {"a", "b"})

    def test_session_file_and_project_edges(self) -> None:
        items = [
            _support.memory(
                "a",
                "first session entry",
                updated_at="2026-12-20T10:00:00+00:00",
                metadata={"session_id": "s1"},
            ),
            _support.memory(
                "b",
                "second session entry",
                updated_at="2026-12-20T10:05:00+00:00",
                metadata={"session_id": "s1"},
            ),
            _support.memory(
                "c",
                "third session entry",
                updated_at="2026-12-20T10:10:00+00:00",
                metadata={"session_id": "s1"},
            ),
            _support.memory("e", "file pair one", metadata={"files": ["src/app.rs", "*"]}),
            _support.memory("f", "file pair two", metadata={"files": ["src/app.rs"]}),
            _support.memory("g", "project pair one", metadata={"project_id": "proj-1"}),
            _support.memory("h", "project pair two", metadata={"project_id": "proj-1"}),
            _support.memory("d", "unrelated standalone", metadata={"files": ["*"]}),
        ]
        body = build_graph(items, sim_pairs=[], include_implicit=True)
        rels = {(frozenset((e["source"], e["target"])), e["relation"]) for e in body["edges"]}
        self.assertIn((frozenset(("a", "b")), "session"), rels)
        self.assertIn((frozenset(("b", "c")), "session"), rels)
        self.assertIn((frozenset(("e", "f")), "file"), rels)
        self.assertIn((frozenset(("g", "h")), "project"), rels)
        self.assertEqual(body["nodes"][0]["session_id"], "s1")
        self.assertEqual(body["nodes"][3]["files"], ["src/app.rs"])
        self.assertNotIn("d", {x for e in body["edges"] for x in (e["source"], e["target"])})
        # A pair is only linked once even if it matches several rules.
        pairs = [(min(e["source"], e["target"]), max(e["source"], e["target"])) for e in body["edges"]]
        self.assertEqual(len(pairs), len(set(pairs)))

    def test_caps_and_disabled_implicit(self) -> None:
        items = [_support.memory(f"n{i}", f"node {i}") for i in range(6)]
        pairs = [(f"n{i}", f"n{i+1}", 0.9) for i in range(5)]
        capped = build_graph(items, sim_pairs=pairs, max_edges=2)
        self.assertEqual(capped["edge_count"], 2)
        disabled = build_graph(items, sim_pairs=pairs, include_implicit=False)
        self.assertEqual(disabled["edge_count"], 0)
        self.assertEqual(disabled["implicit_edges"], 0)

    def test_sqlite_store_has_no_vector_pairs(self) -> None:
        store = _support.new_store("graph")
        try:
            self.assertIsNone(store.similar_memory_pairs(["a", "b"]))
        finally:
            store.close()

    def test_numpy_similarity_helper_ranks_top_neighbors_per_node(self) -> None:
        store = _support.new_store("graph_np")
        try:
            class FakeCursor:
                def execute(self, _sql, _params):
                    pass

                def fetchall(self):
                    return [
                        ("u1", [1.0, 0.0, 0.0]),
                        ("u2", [0.98, 0.19, 0.0]),
                        ("u3", [0.0, 1.0, 0.0]),
                        ("u4", [0.0, 0.99, 0.14]),
                    ]

            pairs = store._similar_pairs_numpy(
                FakeCursor(),
                ["u1", "u2", "u3", "u4"],
                threshold=0.8,
                limit=10,
                per_node=2,
            )
            if pairs is not None:
                got = {(u, v) for u, v, _ in pairs}
                self.assertEqual(got, {("u1", "u2"), ("u3", "u4")})
                for _, _, sim in pairs:
                    self.assertGreaterEqual(sim, 0.95)
        finally:
            store.close()


if __name__ == "__main__":
    unittest.main()
