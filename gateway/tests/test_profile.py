"""Profile builder: static preferences, dynamic recency, buckets, scoping."""
from __future__ import annotations

import unittest
from datetime import datetime, timedelta, timezone

from . import _support

from mem0_ext.intelligence import build_profile


def _now_iso(days_ago: float) -> str:
    return (datetime.now(timezone.utc) - timedelta(days=days_ago)).isoformat(timespec="seconds")


class ProfileTests(unittest.TestCase):
    def setUp(self) -> None:
        self.items = [
            _support.memory(
                "p-static",
                "User prefers Indonesian answers and no emojis.",
                kind="project_learning",
                metadata={"profile_section": "static"},
                updated_at=_now_iso(30),
            ),
            _support.memory(
                "p-decision",
                "Decision: use the Postgres read-model for the gateway.",
                kind="decision",
                updated_at=_now_iso(10),
            ),
            _support.memory(
                "p-error",
                "Fixed the ghost button color bug in the desktop UI.",
                kind="error_resolution",
                updated_at=_now_iso(1),
            ),
            _support.memory(
                "p-session",
                "Session summary: shipped scoped keys and audit log.",
                kind="session_summary",
                updated_at=_now_iso(0.2),
            ),
            _support.memory(
                "p-old-session",
                "Session summary: old work from last month.",
                kind="session_summary",
                updated_at=_now_iso(60),
            ),
            _support.memory(
                "p-other-user",
                "User prefers Indonesian answers and no emojis.",
                user_id="someone-else",
                kind="project_learning",
                metadata={"profile_section": "static"},
            ),
            _support.memory(
                "p-other-app",
                "Decision: another project uses a different store.",
                app_id="other-app",
                kind="decision",
            ),
            _support.memory(
                "p-duplicate",
                "User prefers Indonesian answers and no emojis.",
                kind="project_learning",
                metadata={"profile_section": "static"},
                updated_at=_now_iso(2),
            ),
        ]

    def test_static_and_dynamic_split(self) -> None:
        out = build_profile(self.items, set(), user_id="rafly", limit=10, days=14)
        profile = out["profile"]
        static_ids = {item["id"] for item in profile["static"]}
        dynamic_ids = {item["id"] for item in profile["dynamic"]}
        # The two identical preference memories are deduped; the newest wins.
        self.assertTrue({"p-static", "p-duplicate"} & static_ids)
        self.assertIn("p-decision", static_ids)
        self.assertIn("p-error", dynamic_ids)
        self.assertIn("p-session", dynamic_ids)
        self.assertNotIn("p-old-session", dynamic_ids)
        self.assertNotIn("p-other-user", static_ids | dynamic_ids)

    def test_duplicate_text_is_deduped(self) -> None:
        out = build_profile(self.items, set(), user_id="rafly", limit=10)
        texts = [item["memory"] for item in out["profile"]["static"]]
        self.assertEqual(len(texts), len(set(texts)))

    def test_app_scope_filters_items(self) -> None:
        out = build_profile(self.items, set(), user_id="rafly", app_id="other-app", limit=10)
        ids = {i["id"] for i in out["profile"]["static"] + out["profile"]["dynamic"]}
        self.assertEqual(ids, {"p-other-app"})

    def test_buckets_and_stats(self) -> None:
        out = build_profile(
            self.items,
            set(),
            user_id="rafly",
            buckets=["preferences", "fixes", "sessions", "projects"],
            limit=10,
        )
        buckets = out["profile"]["buckets"]
        self.assertIn("preferences", buckets)
        self.assertEqual({i["id"] for i in buckets["fixes"]}, {"p-error"})
        self.assertIn("p-session", {i["id"] for i in buckets["sessions"]})
        self.assertTrue(buckets["projects"])
        self.assertEqual(out["profile"]["stats"]["considered"], 7)

    def test_hidden_ids_are_excluded(self) -> None:
        out = build_profile(self.items, {"p-error", "p-static"}, user_id="rafly", limit=10)
        ids = {i["id"] for i in out["profile"]["static"] + out["profile"]["dynamic"]}
        self.assertNotIn("p-error", ids)
        self.assertNotIn("p-static", ids)

    def test_expired_memory_is_excluded(self) -> None:
        expired = _support.memory(
            "p-expired",
            "Expired preference that should never surface.",
            kind="decision",
            metadata={"expiration_date": "2020-01-01T00:00:00+00:00"},
        )
        out = build_profile(self.items + [expired], set(), user_id="rafly", limit=10)
        ids = {i["id"] for i in out["profile"]["static"] + out["profile"]["dynamic"]}
        self.assertNotIn("p-expired", ids)


if __name__ == "__main__":
    unittest.main()
