"""Tests for v1.2 zero-LLM-cost accuracy, scoping, freshness, and latency fixes."""
from __future__ import annotations

import importlib.util
import os
import sys
import unittest
from pathlib import Path
from unittest import mock

_GW = Path(__file__).resolve().parents[1]
if str(_GW) not in sys.path:
    sys.path.insert(0, str(_GW))

os.environ.setdefault("MEM0_SERVER_API_KEY", "test-master-key")

from mem0_ext import config as ext_config
from mem0_ext.intelligence import (
    apply_version_freshness,
    lexical_hybrid_fuse,
    normalize_memory_kind,
)


class ExtensionsV12Tests(unittest.TestCase):
    def test_normalize_memory_kind_fixes_false_positive_error_resolutions(self) -> None:
        cases = [
            (
                "Mem0 release v0.1.5 was successfully built and published to GitHub Releases.",
                "verification",
            ),
            (
                "Mem0 release v0.1.5 includes Mem0 Monitor GUI improvements and updater progress bar.",
                "verification",
            ),
            (
                "Mem0 gateway version v0.1.6 includes latency improvements implemented via _prune_subsumed_clauses.",
                "implementation",
            ),
            (
                "User is interested in exploring and evaluating alternative LLM memory repositories.",
                "project_learning",
            ),
            (
                "User inquired whether memories stored by Antigravity are accessible across harnesses.",
                "project_learning",
            ),
            (
                "Mem0 API stats show production usage across 993 stored records.",
                "project_learning",
            ),
            (
                "User decided to always run pytest before pushing gateway changes.",
                "decision",
            ),
        ]
        for text, expected in cases:
            with self.subTest(text=text[:48]):
                self.assertEqual(normalize_memory_kind(text, "error_resolution"), expected)

    def test_normalize_memory_kind_preserves_genuine_errors_and_explicit_kinds(self) -> None:
        genuine_errors = [
            "Fix NameError caused by undefined LOCAL_EMBED_TIMEOUT in llm_proxy.py.",
            "Gateway returned 503 high demand from gemini-3.5-flash-lite during POST /memories.",
            "PowerShell 5.1 failed with && syntax error; use semicolon instead.",
            "Node detail panel UI was clipping horizontally inside left_to_right layout.",
            "High latency in POST /search caused client timeouts.",
            "Perbaikan gagal saat build MSI karena import fmt_date_time hilang.",
        ]
        for text in genuine_errors:
            with self.subTest(text=text[:48]):
                self.assertEqual(normalize_memory_kind(text, "error_resolution"), "error_resolution")

        # Do not rewrite explicit non-error kinds even if text mentions error words.
        self.assertEqual(
            normalize_memory_kind("Decided to fail-closed on 401/403 endpoints.", "decision"),
            "decision",
        )
        self.assertEqual(
            normalize_memory_kind("Session summary covering 503 error debugging.", "session_summary"),
            "session_summary",
        )
        # Do not treat HTTP-like 3-digit counts (418, 512) as HTTP errors.
        self.assertEqual(
            normalize_memory_kind("Corpus contains 418 entries and 512 cache slots.", "error_resolution"),
            "project_learning",
        )

    def test_apply_version_freshness_demotes_stale_releases_only_when_unasked(self) -> None:
        corpus = [
            {"id": "v010", "memory": "Mem0 release v0.1.0 initial build published.", "score": 0.85, "_rrf_score": 0.030},
            {"id": "v015", "memory": "Mem0 release v0.1.5 published with MSI installer.", "score": 0.84, "_rrf_score": 0.029},
            {"id": "v017", "memory": "Desktop version v0.1.7 was built and tested with Core Memory, Reflect, and Bi-Temporal MCP upgrades.", "score": 0.78, "_rrf_score": 0.027},
            {"id": "ext11", "memory": "Mem0 ext v1.1.0 release with hybrid RRF search.", "score": 0.80, "_rrf_score": 0.026},
        ]
        ranked, demoted = apply_version_freshness(corpus, "latest mem0 release", corpus)
        self.assertEqual(demoted, 2)
        self.assertEqual(ranked[0]["id"], "v017")
        # Separate major track (ext v1.1.0) must not overshadow 0.1.7 or be demoted by it.
        ext_item = next(x for x in ranked if x["id"] == "ext11")
        self.assertNotIn("_version_freshness", ext_item)

        # Explicit older version query must keep requested version un-demoted.
        pinned, pinned_demoted = apply_version_freshness(corpus, "what changed in Mem0 v0.1.0", corpus)
        v010 = next(x for x in pinned if x["id"] == "v010")
        self.assertNotIn("_version_freshness", v010)
        self.assertEqual(pinned_demoted, 1)  # only v0.1.5 demoted

        # Historical/changelog query skips version demotion completely.
        hist, hist_demoted = apply_version_freshness(corpus, "mem0 release changelog history", corpus)
        self.assertEqual(hist_demoted, 0)
        self.assertEqual(hist[0]["id"], "v010")

    def test_hybrid_rrf_uses_word_boundary_for_short_plain_terms(self) -> None:
        corpus = [
            {"id": "false_pos", "memory": "Hidden build decision uses update queue.", "score": 0.40},
            {"id": "true_hit", "memory": "CI run passed for id lookup in UI panel.", "score": 0.35},
        ]
        # Query terms "id", "ci", "ui" must NOT match "hidden", "decision", "build".
        fused, added = lexical_hybrid_fuse([], corpus, "ci id ui", overfetch=10)
        self.assertEqual(added, 1)
        self.assertEqual([x["id"] for x in fused], ["true_hit"])

    def test_strict_workspace_scope_preserves_app_id_by_default(self) -> None:
        import server  # noqa: PLC0415

        self.assertFalse(ext_config.EXPAND_WORKSPACE_APP)
        flt = {"AND": [{"user_id": "rafly"}, {"app_id": "rafly-workspace"}]}
        with mock.patch.object(ext_config, "EXPAND_WORKSPACE_APP", False):
            out = server._canonicalize_filters(flt)
        self.assertEqual(out, {"AND": [{"user_id": "rafly"}, {"app_id": "rafly-workspace"}]})

        with mock.patch.object(ext_config, "EXPAND_WORKSPACE_APP", True):
            expanded = server._canonicalize_filters(flt)
        self.assertEqual(expanded, {"AND": [{"user_id": "rafly"}]})

    def test_server_normalize_memory_updates_copy_without_mutating_input(self) -> None:
        import server  # noqa: PLC0415

        raw = {
            "id": "m1",
            "memory": "Mem0 release v0.1.5 was successfully built and published.",
            "metadata": {"kind": "error_resolution", "app_id": "rafly-workspace"},
        }
        norm = server._normalize_memory(raw)
        self.assertEqual(norm["metadata"]["kind"], "verification")
        self.assertEqual(norm["metadata"]["raw_kind"], "error_resolution")
        self.assertEqual(raw["metadata"]["kind"], "error_resolution")

    def test_llm_proxy_tightened_timeouts_and_503_cooldown(self) -> None:
        proxy_path = _GW / "llm_proxy.py"
        env_patch = {
            "MEM0_LLM_KEYS": "k0,k1",
            "MEM0_LLM_MODELS": "m0,m1",
        }
        saved = {k: os.environ.get(k) for k in ("MEM0_LLM_ATTEMPT_TIMEOUT", "MEM0_LLM_TOTAL_DEADLINE", "MEM0_LLM_MODEL_COOLDOWN_SECONDS")}
        try:
            for k in saved:
                os.environ.pop(k, None)
            with mock.patch.dict(os.environ, env_patch, clear=False):
                spec = importlib.util.spec_from_file_location("mem0_llm_proxy_v12_test", proxy_path)
                assert spec and spec.loader
                mod = importlib.util.module_from_spec(spec)
                spec.loader.exec_module(mod)
            self.assertLessEqual(mod.CHAT_ATTEMPT_TIMEOUT, 20.0)
            self.assertLessEqual(mod.CHAT_TOTAL_DEADLINE, 50.0)
            self.assertGreaterEqual(mod.MODEL_COOLDOWN_SECONDS, 90.0)
        finally:
            for k, v in saved.items():
                if v is None:
                    os.environ.pop(k, None)
                else:
                    os.environ[k] = v


if __name__ == "__main__":
    unittest.main()
