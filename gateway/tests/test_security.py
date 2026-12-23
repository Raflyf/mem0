"""Scoped API keys: hashing, scopes, expiry, revocation, and constraints."""
from __future__ import annotations

import unittest
from datetime import datetime, timedelta, timezone

from . import _support

from mem0_ext.security import KeyService, has_scope, hash_token, master_principal


class KeyServiceTests(unittest.TestCase):
    def setUp(self) -> None:
        self.store = _support.new_store("keys")
        self.service = KeyService(self.store, "master-token")
        self.master = master_principal()

    def tearDown(self) -> None:
        self.store.close()

    def test_master_token_has_full_access(self) -> None:
        principal = self.service.authenticate("master-token")
        self.assertIsNotNone(principal)
        self.assertTrue(principal["master"])
        self.assertTrue(has_scope(principal, "delete"))
        self.assertIsNone(self.service.authenticate("wrong-token"))
        self.assertIsNone(self.service.authenticate("tokén-non-ascii"))

    def test_created_key_authenticates_and_never_leaks_hash(self) -> None:
        created = self.service.create_key(name="reader", scopes=["read"], user_id="rafly", app_id="project")
        token = created["token"]
        self.assertTrue(token.startswith("m0k_"))
        self.assertEqual(created["scopes"], ["read"])

        row = self.store.query_one("SELECT key_hash FROM scoped_keys WHERE id = ?", (created["id"],))
        self.assertEqual(row["key_hash"], hash_token(token))
        self.assertNotEqual(row["key_hash"], token)

        listed = self.service.list_keys()
        self.assertEqual(len(listed), 1)
        self.assertNotIn("token", listed[0])
        self.assertNotIn("key_hash", listed[0])

        principal = self.service.authenticate(token)
        self.assertFalse(principal["master"])
        self.assertEqual(principal["user_id"], "rafly")
        self.assertEqual(principal["app_id"], "project")
        self.assertTrue(has_scope(principal, "read"))
        self.assertFalse(has_scope(principal, "write"))
        self.assertFalse(has_scope(principal, "admin"))

    def test_admin_scope_covers_everything(self) -> None:
        created = self.service.create_key(name="admin", scopes=["admin"])
        principal = self.service.authenticate(created["token"])
        self.assertTrue(has_scope(principal, "write"))
        self.assertTrue(has_scope(principal, "delete"))

    def test_revoked_key_stops_working(self) -> None:
        created = self.service.create_key(name="temp", scopes=["read"])
        self.assertTrue(self.service.revoke_key(created["id"]))
        self.assertIsNone(self.service.authenticate(created["token"]))
        self.assertEqual(self.service.list_keys(), [])
        self.assertEqual(len(self.service.list_keys(include_revoked=True)), 1)

    def test_expired_key_stops_working(self) -> None:
        created = self.service.create_key(name="short", scopes=["read"], expires_in_days=1)
        past = (datetime.now(timezone.utc) - timedelta(days=1)).isoformat(timespec="seconds")
        self.store.execute("UPDATE scoped_keys SET expires_at = ? WHERE id = ?", (past, created["id"]))
        self.service._cache.clear()
        self.assertIsNone(self.service.authenticate(created["token"]))

    def test_validation_errors(self) -> None:
        with self.assertRaises(ValueError):
            self.service.create_key(name="", scopes=["read"])
        with self.assertRaises(ValueError):
            self.service.create_key(name="bad", scopes=[])
        with self.assertRaises(ValueError):
            self.service.create_key(name="bad", scopes=["superuser"])
        with self.assertRaises(ValueError):
            self.service.create_key(name="bad", scopes=["read"], expires_in_days=0)
        with self.assertRaises(ValueError):
            self.service.create_key(name="bad", scopes=["read"], expires_in_days=99999)
        self.assertFalse(self.service.revoke_key("key_missing"))

    def test_duplicate_scopes_are_collapsed(self) -> None:
        created = self.service.create_key(name="dup", scopes=["read", "read", "write"])
        self.assertEqual(created["scopes"], ["read", "write"])

    def test_audit_trail_records_key_events(self) -> None:
        created = self.service.create_key(name="audited", scopes=["read"], actor="tester")
        self.service.revoke_key(created["id"], actor="tester")
        rows = self.store.query("SELECT action, actor FROM audit_log ORDER BY created_at")
        actions = [row["action"] for row in rows]
        self.assertIn("create_key", actions)
        self.assertIn("revoke_key", actions)
        self.assertTrue(all(row["actor"] == "tester" for row in rows))


if __name__ == "__main__":
    unittest.main()
