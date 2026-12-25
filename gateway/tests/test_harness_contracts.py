"""Cross-harness regression contract tests (gateway + installed local plugins).

Covers:
1. Always-on gateway contracts (CI-safe): strict workspace lane filtering,
   profile shape/scoping, and presence of /v1/core*, /v1/reflect*, /validity.
2. Optional local harness contracts (skip cleanly when user plugin directories
   are absent, e.g. on GitHub Actions): <private> redaction, lane filters,
   profile injection cap/marker, and v1.1 tool registrations across
   Antigravity, OpenCode, and DSH.
"""
from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import unittest
from pathlib import Path
from unittest import mock

_GW = Path(__file__).resolve().parents[1]
if str(_GW) not in sys.path:
    sys.path.insert(0, str(_GW))

os.environ.setdefault("MEM0_SERVER_API_KEY", "test-master-key")

from mem0_ext import config as ext_config
from mem0_ext.intelligence import build_profile

_HOME = Path.home()
_AG_CORE = _HOME / ".gemini" / "config" / "plugins" / "mem0" / "core"
_OC_VENDOR = _HOME / ".config" / "opencode" / "vendor" / "mem0-opencode-plugin" / "dist"
_DSH_LOCAL_JS = _HOME / ".dsh" / "profiles" / "desktop" / "plugins" / "mem0-deepseek-local" / "dist" / "index.js"
_DSH_JS = _HOME / ".dsh" / "profiles" / "desktop" / "node_modules" / "@mem0" / "deepseek-plugin" / "dist" / "index.js"


def _load_ag_memory_core():
    if str(_AG_CORE) not in sys.path:
        sys.path.insert(0, str(_AG_CORE))
    import memory_core  # noqa: PLC0415

    return memory_core


class GatewayContractTests(unittest.TestCase):
    def test_gateway_exposes_core_reflect_and_validity_routes(self) -> None:
        import server  # noqa: PLC0415

        paths = {route.path for route in server.app.routes if hasattr(route, "path")}
        expected = {
            "/v1/core/",
            "/v1/core/{block}/",
            "/v1/reflect/",
            "/v1/memories/{memory_id}/validity/",
            "/v1/access/keys/",
            "/v1/graph/",
        }
        missing = expected - paths
        self.assertEqual(missing, set(), f"Missing gateway contract routes: {sorted(missing)}")

    def test_gateway_filter_lane_preserves_workspace_and_maps_session_run(self) -> None:
        import server  # noqa: PLC0415

        with mock.patch.object(ext_config, "EXPAND_WORKSPACE_APP", False):
            strict = server._canonicalize_filters(
                {"AND": [{"user_id": "rafly"}, {"app_id": "rafly-workspace"}]}
            )
        self.assertEqual(strict, {"AND": [{"user_id": "rafly"}, {"app_id": "rafly-workspace"}]})

        session_flt = server._canonicalize_filters(
            {"user_id": "rafly", "run_id": "ses_abc123"}
        )
        # run_id should expand to OR(run_id, session_id) for compatibility.
        serialized = json.dumps(session_flt)
        self.assertIn("session_id", serialized)
        self.assertIn("ses_abc123", serialized)

    def test_gateway_profile_contract_excludes_declined_and_other_users(self) -> None:
        items = [
            {
                "id": "p1",
                "user_id": "rafly",
                "app_id": "mem0",
                "memory": "User always runs pytest before pushing.",
                "metadata": {"kind": "decision", "app_id": "mem0"},
                "created_at": "2026-12-23T10:00:00+00:00",
            },
            {
                "id": "p2",
                "user_id": "rafly",
                "app_id": "mem0",
                "memory": "Declined memory should never appear in profile.",
                "metadata": {"kind": "decision", "review_status": "declined", "app_id": "mem0"},
                "created_at": "2026-12-23T10:00:00+00:00",
            },
            {
                "id": "p3",
                "user_id": "other",
                "app_id": "mem0",
                "memory": "Foreign user preference.",
                "metadata": {"kind": "decision", "app_id": "mem0"},
                "created_at": "2026-12-23T10:00:00+00:00",
            },
        ]
        res = build_profile(items, hidden_ids=set(), user_id="rafly", app_id="mem0")
        static_ids = [x["id"] for x in res["profile"]["static"]]
        self.assertEqual(static_ids, ["p1"])
        self.assertIn("buckets", res["profile"])


class LocalHarnessContractTests(unittest.TestCase):
    def test_antigravity_redaction_lane_and_mcp_tools(self) -> None:
        if not (_AG_CORE / "memory_core.py").is_file():
            self.skipTest("Antigravity mem0 plugin not installed on this runner")
        mc = _load_ag_memory_core()
        samples = [
            "keep <private>secret123</private> end",
            "keep <private note='x'>multi\nline\nsecret</private > end",
            "keep <private/> end",
            "keep <private>unclosed-secret",
        ]
        for s in samples:
            with self.subTest(sample=s[:30]):
                out = mc.redact(s)
                self.assertNotIn("secret", out)
                self.assertIn("[REDACTED]", out)

        repo = mc.RepoContext(
            root=r"D:\opensource\mem0-public",
            cwd=r"D:\opensource\mem0-public",
            identity="https://github.com/Raflyf/mem0",
            app_id="mem0",
            project_id="mem0-abc1234567",
            directory="",
            branch="main",
            head_sha="0000000",
        )
        flt = mc._search_filters("rafly", repo, "repo")
        self.assertEqual(flt, {"AND": [{"user_id": "rafly"}, {"app_id": "mem0"}]})

        mcp_text = (_AG_CORE / "mcp_server.py").read_text(encoding="utf-8")
        for tool in ("search_memories", "save_memory", "get_memory", "core_memory", "reflect"):
            self.assertIn(f'"{tool}"', mcp_text)

    def test_opencode_privacy_profile_and_tool_contracts(self) -> None:
        privacy_js = _OC_VENDOR / "privacy.js"
        index_js = _OC_VENDOR / "index.js"
        if not privacy_js.is_file() or not shutil.which("node"):
            self.skipTest("OpenCode mem0 plugin or node not available on this runner")

        script = (
            f"import {{ redactPrivate, formatProfilePayload, sanitizeMemoryBlock }} from {json.dumps(privacy_js.as_uri())};\n"
            "const samples = [\n"
            "  'a <private>sec1</private> b',\n"
            "  'a <private x=1>multi\\nsec2</private > b',\n"
            "  'a <private/> b',\n"
            "  'a <private>sec3-unclosed'\n"
            "];\n"
            "for (const s of samples) {\n"
            "  const out = redactPrivate(s);\n"
            "  if (out.includes('sec') || !out.includes('[REDACTED]')) throw new Error('bad redact: ' + out);\n"
            "}\n"
            "const prof = formatProfilePayload({ profile: {\n"
            "  static: Array.from({length: 8}, (_, i) => ({ memory: `Rule ${i} <private>tok${i}</private>` })),\n"
            "  dynamic: []\n"
            "}});\n"
            "if (!prof.startsWith('## Mem0 Profile')) throw new Error('missing profile marker');\n"
            "if (prof.includes('tok')) throw new Error('profile leaked private');\n"
            "const bullets = prof.split('\\n').filter(l => l.startsWith('- '));\n"
            "if (bullets.length !== 6) throw new Error('expected 6 bullets, got ' + bullets.length);\n"
            "const dedup = sanitizeMemoryBlock('- alpha\\n- alpha\\n- beta', { seenLines: new Set() }, { maxChars: 200 });\n"
            "if (dedup.split('\\n').filter(l => l.startsWith('- ')).length !== 2) throw new Error('dedupe failed');\n"
            "console.log('OPENCODE_CONTRACT_OK');\n"
        )
        res = subprocess.run(
            ["node", "--input-type=module", "-e", script],
            text=True,
            capture_output=True,
            timeout=15,
        )
        self.assertEqual(res.returncode, 0, f"node failed: {res.stderr}")
        self.assertIn("OPENCODE_CONTRACT_OK", res.stdout)

        idx_txt = index_js.read_text(encoding="utf-8")
        for tool in ("core_memory", "reflect_memories", "get_memory_validity"):
            self.assertIn(tool, idx_txt)

    def test_dsh_redaction_profile_and_tool_contracts(self) -> None:
        target = _DSH_LOCAL_JS if _DSH_LOCAL_JS.is_file() else _DSH_JS
        if not target.is_file():
            self.skipTest("DSH mem0 plugin not installed on this runner")
        txt = target.read_text(encoding="utf-8")
        self.assertIn("SECRET_PATTERNS", txt)
        self.assertIn("<private", txt)
        self.assertIn("## Mem0 Profile", txt)
        for tool in ("core_memory", "reflect_memories", "get_memory_validity"):
            self.assertIn(f'name: "{tool}"', txt)


if __name__ == "__main__":
    unittest.main()
