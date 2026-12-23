"""Chunker behaviour: structure preservation, budgets, and type detection."""
from __future__ import annotations

import unittest

from . import _support  # noqa: F401  (sets env + sys.path)

from mem0_ext.chunker import chunk_text, detect_type


class ChunkerTests(unittest.TestCase):
    def test_detect_type_from_extension_and_content(self) -> None:
        self.assertEqual(detect_type("plain words", title="notes.md"), "markdown")
        self.assertEqual(detect_type("fn main() {}", title="main.rs"), "code")
        self.assertEqual(detect_type("# Title\n\nBody"), "markdown")
        self.assertEqual(detect_type("just a paragraph"), "text")

    def test_markdown_headings_become_chunk_metadata(self) -> None:
        content = (
            "# Alpha\n\n" + ("alpha body " * 40) + "\n\n"
            "## Beta\n\n" + ("beta body " * 40) + "\n"
        )
        chunks, kind = chunk_text(content, title="doc.md", max_chars=400, overlap=40)
        self.assertEqual(kind, "markdown")
        self.assertGreaterEqual(len(chunks), 2)
        paths = [c.metadata.get("heading_path") for c in chunks]
        self.assertTrue(any("Alpha" in str(p) for p in paths if p))
        self.assertTrue(any("Beta" in str(p) for p in paths if p))
        self.assertEqual([c.index for c in chunks], list(range(len(chunks))))

    def test_fenced_code_stays_intact_when_it_fits(self) -> None:
        fence = "```python\ndef add(a, b):\n    return a + b\n```"
        content = f"# Example\n\nIntro text.\n\n{fence}\n\nOutro text."
        chunks, _ = chunk_text(content, title="example.md", max_chars=1200, overlap=0)
        joined = "\n\n".join(c.content for c in chunks)
        self.assertIn(fence, joined)

    def test_text_chunks_respect_budget_and_overlap(self) -> None:
        content = " ".join(f"word{i}" for i in range(400))
        chunks, kind = chunk_text(content, max_chars=300, overlap=40)
        self.assertEqual(kind, "text")
        self.assertGreater(len(chunks), 1)
        for chunk in chunks:
            self.assertLessEqual(len(chunk.content), 300)
        # Consecutive chunks share an overlap tail.
        self.assertIn(chunks[0].content[-20:], chunks[1].content)

    def test_empty_and_whitespace_content_yields_no_chunks(self) -> None:
        chunks, _ = chunk_text("   \n\n  ")
        self.assertEqual(chunks, [])

    def test_tilde_fence_and_code_indentation_preserved(self) -> None:
        md = "# Code\n\n~~~python\n" + "\n".join(f"    line_{i} = {i}" for i in range(40)) + "\n~~~\n"
        chunks, _ = chunk_text(md, title="doc.md", max_chars=240, overlap=0)
        self.assertTrue(all("~~~" in c.content for c in chunks))
        code = "def big():\n" + "\n".join(f"    x_{i} = {i}" for i in range(30))
        code_chunks, kind = chunk_text(code, title="main.py", max_chars=240, overlap=20)
        self.assertEqual(kind, "code")
        self.assertTrue(any("    x_5 = 5" in c.content for c in code_chunks))
        self.assertTrue(all(len(c.content) <= 240 for c in code_chunks))

    def test_oversized_word_with_overlap_respects_budget(self) -> None:
        content = "intro " + ("A" * 500) + " outro"
        chunks, _ = chunk_text(content, max_chars=220, overlap=30)
        self.assertTrue(all(len(c.content) <= 220 for c in chunks))


if __name__ == "__main__":
    unittest.main()
