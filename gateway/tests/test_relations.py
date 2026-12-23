"""Relations, review queue, supersede visibility, and semantic forget previews."""
from __future__ import annotations

import unittest

from . import _support

from mem0_ext.intelligence import RelationService


class RelationTests(unittest.TestCase):
    def setUp(self) -> None:
        self.store = _support.new_store("relations")
        self.service = RelationService(self.store)
        self.service.memory_lookup = lambda mid: None

    def tearDown(self) -> None:
        self.store.close()

    def test_classify_relation_buckets(self) -> None:
        same = "User prefers Indonesian answers with no emojis."
        self.assertEqual(RelationService.classify_relation(same, same)[0], "duplicate")
        update = "Correction: user now prefers English answers."
        self.assertEqual(
            RelationService.classify_relation("User prefers Indonesian answers.", update)[0],
            "updates",
        )
        extended = same + " Always answer with concrete evidence."
        self.assertEqual(RelationService.classify_relation(same, extended)[0], "extends")
        self.assertEqual(
            RelationService.classify_relation("Completely unrelated topic.", "Another thing.")[0],
            "linked",
        )

    def test_propose_relations_creates_review_without_auto_hiding(self) -> None:
        old = _support.memory("old-1", "User prefers Indonesian answers with no emojis.")
        new = _support.memory("new-1", "User prefers Indonesian answers with no emojis.")
        created = self.service.propose_relations([new], [old, new])
        self.assertTrue(created)
        self.assertEqual(created[0]["relation"], "duplicate")
        review = self.service.list_review()
        self.assertEqual(review["total"], 1)
        self.assertEqual(review["results"][0]["kind"], "relation")
        # Suggested relations must not hide memories until confirmed.
        self.assertNotIn("old-1", self.service.hidden_memory_ids())
        self.service.decide_review(review["results"][0]["id"], "approve", "tester")
        self.assertIn("old-1", self.service.hidden_memory_ids())

    def test_declining_review_keeps_old_memory_visible(self) -> None:
        old = _support.memory("old-2", "Deploy gateway on port 8000.")
        new = _support.memory("new-2", "Deploy gateway on port 8000.")
        self.service.propose_relations([new], [old, new])
        review = self.service.list_review()["results"][0]
        self.service.decide_review(review["id"], "approve", "tester")
        self.assertIn("old-2", self.service.hidden_memory_ids())
        decided = self.service.decide_review(review["id"], "decline", "tester")
        self.assertEqual(decided["status"], "declined")
        self.assertNotIn("old-2", self.service.hidden_memory_ids())

    def test_confirm_and_undo_relation_status(self) -> None:
        rel = self.service._insert_relation("a", "b", "updates", 0.8, status="suggested", create_review=False)
        confirmed = self.service.set_relation_status(rel["id"], "confirm", "tester")
        self.assertEqual(confirmed["status"], "confirmed")
        undone = self.service.set_relation_status(rel["id"], "undo", "tester")
        self.assertEqual(undone["status"], "suggested")
        with self.assertRaises(ValueError):
            self.service.set_relation_status(rel["id"], "nonsense", "tester")

    def test_relations_for_reports_direction(self) -> None:
        self.service._insert_relation("src-1", "dst-1", "extends", 0.7, create_review=False)
        outgoing = self.service.relations_for("src-1")
        incoming = self.service.relations_for("dst-1")
        self.assertEqual(outgoing[0]["direction"], "outgoing")
        self.assertEqual(incoming[0]["direction"], "incoming")

    def test_forget_preview_lifecycle(self) -> None:
        candidates = [
            {"id": "m-1", "memory": "forget me", "score": 0.9, "metadata": {"kind": "record"}},
            {"id": "m-2", "memory": "keep me", "score": 0.5, "metadata": {}},
        ]
        preview = self.service.create_forget_preview(
            owner_id="master",
            query="forget",
            user_id="rafly",
            app_id="rafly-workspace",
            agent_id=None,
            candidates=candidates,
            ttl_seconds=60,
        )
        self.assertTrue(preview["dry_run"])
        self.assertEqual(preview["count"], 2)
        stored = self.service.get_forget_preview(preview["token"])
        self.assertIsNotNone(stored)
        self.assertIsNone(stored["used_at"])
        self.service.mark_forget_preview_used(preview["token"])
        self.assertIsNotNone(self.service.get_forget_preview(preview["token"])["used_at"])
        self.assertIsNone(self.service.get_forget_preview("fgt_missing"))

    def test_forget_preview_caps_ttl_and_candidates(self) -> None:
        preview = self.service.create_forget_preview(
            owner_id="master",
            query="q",
            user_id=None,
            app_id=None,
            agent_id=None,
            candidates=[{"id": f"m-{i}", "memory": "x"} for i in range(150)],
            ttl_seconds=99999,
        )
        self.assertEqual(preview["count"], 100)

    def test_claim_forget_preview_is_atomic(self) -> None:
        preview = self.service.create_forget_preview(
            owner_id="master",
            query="q",
            user_id=None,
            app_id=None,
            agent_id=None,
            candidates=[{"id": "m-1", "memory": "x"}],
        )
        self.assertTrue(self.service.claim_forget_preview(preview["token"]))
        self.assertFalse(self.service.claim_forget_preview(preview["token"]))

    def test_dream_cycle_isolates_tenants_and_skips_declined(self) -> None:
        from mem0_ext.intelligence import DreamingWorker, run_dream_cycle

        text = "User prefers Indonesian responses without emojis."
        alice_a = _support.memory("a-1", text, user_id="alice", metadata={"app_id": "app-1"})
        bob_a = _support.memory("b-1", text, user_id="bob", metadata={"app_id": "app-1"})
        # Cross-tenant identical memories must NOT produce a duplicate review.
        stats = run_dream_cycle(self.store, [alice_a, bob_a], dry_run=False)
        self.assertEqual(stats["duplicates_found"], 0)

        alice_b = _support.memory("a-2", text, user_id="alice", metadata={"app_id": "app-1"})
        stats2 = run_dream_cycle(self.store, [alice_a, alice_b], dry_run=False)
        self.assertEqual(stats2["reviews_created"], 1)
        rev = self.service.list_review()["results"][0]
        self.service.decide_review(rev["id"], "decline", "tester")
        # Declined duplicate pair must NOT be re-proposed on next cycle.
        stats3 = run_dream_cycle(self.store, [alice_a, alice_b], dry_run=False)
        self.assertEqual(stats3["reviews_created"], 0)

        worker = DreamingWorker(lambda: [alice_a, alice_b], self.store)
        worker.run_once(dry_run=True)
        self.assertEqual(worker.status()["runs"], 0)
        self.assertIsNone(worker.status()["last_run"])


if __name__ == "__main__":
    unittest.main()
