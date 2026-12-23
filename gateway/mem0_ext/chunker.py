"""Deterministic, dependency-free content chunker for RAG-lite documents.

Markdown is split on heading hierarchy while fenced code blocks stay intact
when they fit the budget (oversized fences are split and re-wrapped).  Source
code is split on blank-line / indentation boundaries, and plain text on
paragraphs and word boundaries.  No LLM calls are involved.
"""
from __future__ import annotations

import os
import re
from dataclasses import dataclass, field
from typing import Dict, List, Optional, Tuple

from . import config


@dataclass
class TextChunk:
    content: str
    index: int = 0
    metadata: Dict[str, object] = field(default_factory=dict)


_MD_EXT = {".md", ".markdown", ".mdx", ".rst"}
_CODE_EXT = {
    ".py", ".pyi", ".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".rs", ".go",
    ".java", ".kt", ".kts", ".c", ".h", ".cc", ".cpp", ".hpp", ".cs", ".rb",
    ".php", ".swift", ".scala", ".sh", ".bash", ".zsh", ".ps1", ".css", ".scss",
    ".html", ".htm", ".xml", ".yml", ".yaml", ".toml", ".ini", ".sql", ".lua",
    ".json", ".jsonc", ".vue", ".svelte", ".dart", ".ex", ".exs", ".erl", ".zig",
}
_CODE_MIME_HINTS = ("javascript", "typescript", "python", "x-python", "rust", "java",
                    "go", "c++", "x-c", "yaml", "json", "xml", "sql", "shell")
_HEADING_RE = re.compile(r"^(#{1,6})\s+(.+?)\s*#*\s*$")
_FENCE_RE = re.compile(r"^\s*(```+|~~~+)\s*([\w.+#-]*)\s*$")


def detect_type(content: str, mime_type: str = "", title: str = "", source: str = "") -> str:
    mt = (mime_type or "").strip().lower()
    name = ""
    for candidate in (title, source):
        if candidate:
            base = candidate.split("?", 1)[0]
            ext = os.path.splitext(base)[1].lower()
            if ext:
                name = base.lower()
                break
    ext = os.path.splitext(name)[1].lower() if name else ""
    if "markdown" in mt or ext in _MD_EXT:
        return "markdown"
    if ext in _CODE_EXT or any(h in mt for h in _CODE_MIME_HINTS):
        return "code"
    stripped = content.lstrip()
    if stripped.startswith(("# ", "## ", "### ")) or "```" in content[:4000]:
        return "markdown"
    return "text"


def _estimate_tokens(text: str) -> int:
    return max(1, (len(text) + 3) // 4)


def _split_words(text: str, max_chars: int, overlap: int) -> List[str]:
    text = text.strip()
    if not text:
        return []
    if len(text) <= max_chars:
        return [text]
    words = text.split()
    if not words:
        return [text[i : i + max_chars] for i in range(0, len(text), max_chars)]
    chunks: List[str] = []
    cur: List[str] = []
    cur_len = 0
    for word in words:
        add = len(word) + (1 if cur else 0)
        if cur and cur_len + add > max_chars:
            chunk = " ".join(cur)
            chunks.append(chunk)
            # Word-boundary overlap from the tail of the previous chunk.
            if overlap > 0:
                tail: List[str] = []
                tail_len = 0
                for prev in reversed(cur):
                    n = len(prev) + (1 if tail else 0)
                    if tail_len + n > overlap:
                        break
                    tail.insert(0, prev)
                    tail_len += n
                cur = tail
                cur_len = tail_len
            else:
                cur = []
                cur_len = 0
        if not cur and len(word) > max_chars:
            for i in range(0, len(word), max_chars):
                piece = word[i : i + max_chars]
                chunks.append(piece)
            continue
        if cur and len(word) > max_chars:
            chunks.append(" ".join(cur))
            cur = []
            cur_len = 0
            for i in range(0, len(word), max_chars):
                chunks.append(word[i : i + max_chars])
            continue
        cur.append(word)
        cur_len += add
    if cur:
        last = " ".join(cur)
        if not chunks or last != chunks[-1]:
            chunks.append(last)
    return chunks


def _fence_wrapped_split(block: str, max_chars: int) -> List[str]:
    lines = block.splitlines()
    if not lines:
        return []
    first = lines[0]
    m = _FENCE_RE.match(first)
    fence = m.group(1) if m else "```"
    lang = (m.group(2) or "") if m else ""
    closing = lines[-1] if _FENCE_RE.match(lines[-1] or "") and _FENCE_RE.match(lines[-1]).group(1)[0] == fence[0] else None
    body_lines = lines[1:-1] if closing else lines[1:]
    prefix = f"{fence}{lang}\n"
    suffix = f"\n{fence}"
    budget = max(60, max_chars - len(prefix) - len(suffix))
    pieces: List[str] = []
    cur: List[str] = []
    cur_len = 0
    for line in body_lines:
        line_len = len(line) + 1
        if cur and cur_len + line_len > budget:
            pieces.append(prefix + "\n".join(cur) + suffix)
            cur = []
            cur_len = 0
        if line_len > budget:
            if cur:
                pieces.append(prefix + "\n".join(cur) + suffix)
                cur = []
                cur_len = 0
            for i in range(0, len(line), budget):
                pieces.append(prefix + line[i : i + budget] + suffix)
            continue
        cur.append(line)
        cur_len += line_len
    if cur:
        pieces.append(prefix + "\n".join(cur) + suffix)
    return pieces or [block[:max_chars]]


def _split_blocks(text: str, max_chars: int, overlap: int) -> List[str]:
    """Split text on blank lines while keeping fenced code blocks intact."""
    blocks: List[str] = []
    cur: List[str] = []
    in_fence = False
    marker = ""
    for line in text.splitlines():
        fm = _FENCE_RE.match(line)
        if fm:
            token = fm.group(1)
            if not in_fence:
                if cur:
                    blocks.append("\n".join(cur).strip())
                    cur = []
                in_fence = True
                marker = token[0]
            elif token[0] == marker:
                cur.append(line)
                blocks.append("\n".join(cur).strip())
                cur = []
                in_fence = False
                marker = ""
                continue
        if in_fence:
            cur.append(line)
            continue
        if not line.strip():
            if cur:
                blocks.append("\n".join(cur).strip())
                cur = []
        else:
            cur.append(line)
    if cur:
        blocks.append("\n".join(cur).strip())

    units: List[str] = []
    for block in blocks:
        if not block:
            continue
        if len(block) <= max_chars:
            units.append(block)
        elif _FENCE_RE.match(block.splitlines()[0]):
            units.extend(_fence_wrapped_split(block, max_chars))
        else:
            units.extend(_split_words(block, max_chars, overlap))
    if not units:
        return []

    chunks: List[str] = []
    cur_units: List[str] = []
    cur_len = 0
    for unit in units:
        add = len(unit) + (2 if cur_units else 0)
        if cur_units and cur_len + add > max_chars:
            chunks.append("\n\n".join(cur_units))
            cur_units = []
            cur_len = 0
        cur_units.append(unit)
        cur_len += add
    if cur_units:
        chunks.append("\n\n".join(cur_units))

    if overlap > 0 and len(chunks) > 1:
        merged: List[str] = [chunks[0]]
        for nxt in chunks[1:]:
            prev = merged[-1]
            if len(nxt) >= max_chars:
                body = nxt
            else:
                room = min(overlap, max(0, max_chars - len(nxt) - 2))
                tail = prev[-room:] if room > 0 else ""
                cut = tail.find(" ")
                if cut >= 0 and cut < len(tail) - 1:
                    tail = tail[cut + 1 :]
                body = (tail + "\n\n" + nxt) if tail else nxt
            merged.append(body)
        chunks = merged
    return chunks


def _markdown_sections(content: str) -> List[Tuple[str, str]]:
    sections: List[Tuple[str, str]] = []
    stack: List[Tuple[int, str]] = []
    cur_path: List[str] = []
    cur_lines: List[str] = []
    in_fence = False
    fence_char = ""
    fence_len = 0

    def flush() -> None:
        if cur_lines and "\n".join(cur_lines).strip():
            sections.append((" / ".join(cur_path), "\n".join(cur_lines).strip()))
        cur_lines.clear()

    for line in content.splitlines():
        fm = _FENCE_RE.match(line)
        if fm:
            token = fm.group(1)
            if not in_fence:
                in_fence = True
                fence_char = token[0]
                fence_len = len(token)
            elif token[0] == fence_char and len(token) >= fence_len:
                in_fence = False
                fence_char = ""
                fence_len = 0
            cur_lines.append(line)
            continue
        hm = None if in_fence else _HEADING_RE.match(line)
        if hm:
            flush()
            level = len(hm.group(1))
            title = hm.group(2).strip()
            while stack and stack[-1][0] >= level:
                stack.pop()
            stack.append((level, title))
            cur_path = [t for _, t in stack]
        cur_lines.append(line)
    flush()
    return sections or [("", content.strip())]


def _code_chunks(content: str, max_chars: int, overlap: int) -> List[str]:
    # Keep logical blocks together; split only blocks larger than the budget.
    lines = content.splitlines()
    blocks: List[str] = []
    cur: List[str] = []
    for line in lines:
        if not line.strip():
            if cur:
                blocks.append("\n".join(cur))
                cur = []
        else:
            if cur and not line[:1].isspace() and not cur[-1][:1].isspace() and len("\n".join(cur)) > max_chars // 2:
                # A new top-level declaration after a substantial block.
                blocks.append("\n".join(cur))
                cur = []
            cur.append(line)
    if cur:
        blocks.append("\n".join(cur))

    units: List[str] = []
    for block in blocks:
        if not block.strip():
            continue
        if len(block) <= max_chars:
            units.append(block)
        else:
            # Split oversized code blocks on line boundaries to preserve indentation.
            cur_lines: List[str] = []
            cur_len = 0
            for ln in block.splitlines():
                ln_add = len(ln) + (1 if cur_lines else 0)
                if cur_lines and cur_len + ln_add > max_chars:
                    units.append("\n".join(cur_lines))
                    cur_lines = []
                    cur_len = 0
                if len(ln) > max_chars:
                    for i in range(0, len(ln), max_chars):
                        units.append(ln[i : i + max_chars])
                else:
                    cur_lines.append(ln)
                    cur_len += ln_add
            if cur_lines:
                units.append("\n".join(cur_lines))

    chunks: List[str] = []
    cur_units: List[str] = []
    cur_len = 0
    for unit in units:
        add = len(unit) + (2 if cur_units else 0)
        if cur_units and cur_len + add > max_chars:
            chunks.append("\n\n".join(cur_units))
            cur_units = []
            cur_len = 0
        cur_units.append(unit)
        cur_len += add
    if cur_units:
        chunks.append("\n\n".join(cur_units))

    if overlap > 0 and len(chunks) > 1:
        merged: List[str] = [chunks[0]]
        for nxt in chunks[1:]:
            if len(nxt) >= max_chars:
                merged.append(nxt)
                continue
            room = min(overlap, max(0, max_chars - len(nxt) - 1))
            tail = merged[-1][-room:] if room > 0 else ""
            nl = tail.find("\n")
            if nl >= 0 and nl < len(tail) - 1:
                tail = tail[nl + 1 :]
            merged.append((tail + "\n" + nxt) if tail else nxt)
        chunks = merged
    return chunks


def chunk_text(
    content: str,
    mime_type: str = "",
    title: str = "",
    source: str = "",
    max_chars: Optional[int] = None,
    overlap: Optional[int] = None,
) -> Tuple[List[TextChunk], str]:
    """Return (chunks, detected_type). ``content`` must already be validated."""
    max_chars = max(200, int(max_chars or config.DOC_CHUNK_SIZE))
    overlap = max(0, min(int(config.DOC_CHUNK_OVERLAP if overlap is None else overlap), max_chars // 2))
    content = content.replace("\r\n", "\n").replace("\r", "\n").strip("\ufeff")
    kind = detect_type(content, mime_type, title, source)
    pieces: List[Tuple[str, Dict[str, object]]] = []
    if kind == "markdown":
        for path, section in _markdown_sections(content):
            for piece in _split_blocks(section, max_chars, overlap):
                pieces.append((piece, {"heading_path": path} if path else {}))
    elif kind == "code":
        lang = os.path.splitext(title or source or "")[1].lstrip(".") or ""
        for piece in _code_chunks(content, max_chars, overlap):
            pieces.append((piece, {"language": lang} if lang else {}))
    else:
        for piece in _split_blocks(content, max_chars, overlap):
            pieces.append((piece, {}))
    chunks: List[TextChunk] = []
    for idx, (piece, meta) in enumerate(pieces):
        piece = piece.strip()
        if not piece:
            continue
        meta = dict(meta)
        meta["tokens_estimate"] = _estimate_tokens(piece)
        chunks.append(TextChunk(content=piece, index=len(chunks), metadata=meta))
    return chunks, kind
