#!/usr/bin/env python3
"""Code quality ratchet for gt3-cup-racer.

Enforces:
- Maximum line count per Rust source file (no grandfathered exceptions).
- Zero #[expect(...)] / #![expect(...)] attributes in crates/**/*.rs.
- Leading //! module doc comment on every file in crates/**/*.rs.
- Minimum line-coverage floors for `sim` and `game` from `cargo llvm-cov --json`.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
RATCHET_PATH = REPO_ROOT / "quality-ratchet.json"
CRATES_DIR = REPO_ROOT / "crates"

EXPECT_PATTERN = re.compile(r"#!?\[(?:cfg_attr\([^)]*,\s*)?expect\(")
DOC_PATH_PREFIXES = ("crates/", "assets/", "docs/", "scripts/", "tests/", ".githooks/", ".agents/")
DOC_ROOT_FILES = (
    "Cargo.toml",
    "clippy.toml",
    "rustfmt.toml",
    "rust-toolchain.toml",
    "quality-ratchet.json",
    "bench-baseline.json",
    "AGENTS.md",
)
INLINE_CODE_PATTERN = re.compile(r"`([^`\n]+)`")
SYMBOL_IN_FILE_PATTERN = re.compile(r"`([A-Za-z_][A-Za-z0-9_]*)`\s+in\s+`([^`\n]+)`")
FENCE_PATTERN = re.compile(r"^\s*```")
PLACEHOLDER_CHARS = set("<>*?{}[]")


def strip_line_comments(text: str) -> str:
    """Removes // line comments so doc/comment examples are not counted as attributes."""
    lines = []
    for line in text.splitlines():
        idx = line.find("//")
        lines.append(line if idx == -1 else line[:idx])
    return "\n".join(lines)


def scan_rust_files() -> dict[str, tuple[int, int, bool]]:
    """Returns {posix_rel_path: (line_count, expect_count, has_module_doc)} for crates/**/*.rs."""
    results: dict[str, tuple[int, int, bool]] = {}
    for path in sorted(CRATES_DIR.rglob("*.rs")):
        rel = path.relative_to(REPO_ROOT).as_posix()
        text = path.read_text(encoding="utf-8")
        lines = text.splitlines()
        line_count = len(lines)
        expect_count = len(EXPECT_PATTERN.findall(strip_line_comments(text)))
        first_line = lines[0].lstrip("\ufeff") if lines else ""
        has_module_doc = first_line.startswith("//!")
        results[rel] = (line_count, expect_count, has_module_doc)
    return results


def load_ratchet(path: Path = RATCHET_PATH) -> dict:
    if not path.is_file():
        print(f"error: missing ratchet config at {path}", file=sys.stderr)
        sys.exit(1)
    with path.open("r", encoding="utf-8") as f:
        return json.load(f)


def cmd_check_files(ratchet_path: Path) -> int:
    cfg = load_ratchet(ratchet_path)
    max_lines = int(cfg["max_file_lines"])

    scanned = scan_rust_files()
    errors: list[str] = []

    for rel, (lines, expects, has_module_doc) in scanned.items():
        if lines > max_lines:
            errors.append(
                f"file-size limit violation: {rel} has {lines} lines (max: {max_lines}). "
                "Split into smaller modules."
            )

        if expects > 0:
            errors.append(
                f"expect-budget violation: {rel} has {expects} #[expect(...)] attributes (max: 0). "
                "Fix the lint cleanly instead of adding #[expect]."
            )

        if not has_module_doc:
            errors.append(
                f"module-doc violation: {rel} must start with a //! module doc comment."
            )

    if errors:
        for err in errors:
            print(f"error: {err}", file=sys.stderr)
        return 1

    print(
        f"[quality-ratchet] {len(scanned)} Rust files OK "
        f"(max {max_lines} lines, 0 #[expect] attributes, all have //! module docs)."
    )
    return 0


def cmd_check_coverage(ratchet_path: Path, crate_name: str) -> int:
    cfg = load_ratchet(ratchet_path)
    floors: dict[str, float] = cfg.get("coverage_floors", {})
    if crate_name not in floors:
        print(
            f"error: crate '{crate_name}' missing from coverage_floors in {ratchet_path}",
            file=sys.stderr,
        )
        return 1

    raw = sys.stdin.read()
    try:
        report = json.loads(raw)
        pct = float(report["data"][0]["totals"]["lines"]["percent"])
    except (json.JSONDecodeError, KeyError, IndexError, TypeError, ValueError) as exc:
        print(f"error: failed to parse cargo llvm-cov JSON output: {exc}", file=sys.stderr)
        return 1

    floor = float(floors[crate_name])
    print(f"[coverage] {crate_name}: {pct:.2f}% line coverage (floor: {floor:.1f}%)")

    if pct + 1e-9 < floor:
        print(
            f"error: coverage ratchet violation for '{crate_name}': {pct:.2f}% < floor {floor:.1f}%. "
            "Add unit tests instead of lowering the floor.",
            file=sys.stderr,
        )
        return 1

    if pct >= floor + 0.5:
        print(
            f"[ratchet-opportunity] {crate_name} coverage ({pct:.2f}%) is >= 0.5% above floor ({floor:.1f}%). "
            "Consider bumping coverage_floors in quality-ratchet.json."
        )
    return 0


def strip_fenced_blocks(text: str) -> str:
    """Replaces fenced code block contents with blank lines while preserving line numbers."""
    in_fence = False
    out: list[str] = []
    for line in text.splitlines():
        if FENCE_PATTERN.match(line):
            in_fence = not in_fence
            out.append("")
        elif in_fence:
            out.append("")
        else:
            out.append(line)
    return "\n".join(out)


def extract_repo_path(token: str) -> str | None:
    """Returns a normalized repo-relative path if token looks like a concrete repo path."""
    cleaned = token.strip()
    if not cleaned:
        return None
    if cleaned.startswith("./scripts/"):
        cleaned = cleaned[2:].split()[0]
    elif " " in cleaned:
        return None
    if any(ch in cleaned for ch in PLACEHOLDER_CHARS) or "..." in cleaned:
        return None
    cleaned = cleaned.split("#", 1)[0].rstrip("/")
    if not cleaned:
        return None
    if cleaned in DOC_ROOT_FILES:
        return cleaned
    if cleaned.startswith(DOC_PATH_PREFIXES):
        return cleaned
    return None


def doc_files_to_check() -> list[Path]:
    files: list[Path] = []
    agents_md = REPO_ROOT / "AGENTS.md"
    if agents_md.is_file():
        files.append(agents_md)
    game_readme = REPO_ROOT / "crates" / "game" / "README.md"
    if game_readme.is_file():
        files.append(game_readme)
    skills_dir = REPO_ROOT / ".agents" / "skills"
    if skills_dir.is_dir():
        files.extend(sorted(skills_dir.rglob("SKILL.md")))
    return files


def cmd_check_docs() -> int:
    docs = doc_files_to_check()
    errors: list[str] = []
    checked_paths = 0
    checked_symbols = 0

    for doc in docs:
        rel_doc = doc.relative_to(REPO_ROOT).as_posix()
        prose = strip_fenced_blocks(doc.read_text(encoding="utf-8"))
        for line_no, line in enumerate(prose.splitlines(), start=1):
            for match in INLINE_CODE_PATTERN.finditer(line):
                repo_path = extract_repo_path(match.group(1))
                if repo_path is None:
                    continue
                checked_paths += 1
                target = REPO_ROOT / repo_path
                if not target.exists():
                    errors.append(
                        f"doc drift in {rel_doc}:{line_no}: path `{repo_path}` does not exist."
                    )

            for match in SYMBOL_IN_FILE_PATTERN.finditer(line):
                symbol = match.group(1)
                raw_path = match.group(2)
                repo_path = extract_repo_path(raw_path)
                if repo_path is None:
                    continue
                target = REPO_ROOT / repo_path
                if not target.exists():
                    continue
                checked_symbols += 1
                sym_re = re.compile(rf"\b{re.escape(symbol)}\b")
                search_files = sorted(target.rglob("*.rs")) if target.is_dir() else [target]
                if not any(sym_re.search(f.read_text(encoding="utf-8")) for f in search_files if f.is_file()):
                    errors.append(
                        f"doc drift in {rel_doc}:{line_no}: symbol `{symbol}` not found in `{repo_path}`."
                    )

    if errors:
        for err in errors:
            print(f"error: {err}", file=sys.stderr)
        return 1

    print(
        f"[doc-drift] {len(docs)} doc files OK "
        f"({checked_paths} paths, {checked_symbols} symbol references verified)."
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Code quality ratchet checker.")
    parser.add_argument(
        "--config",
        type=Path,
        default=RATCHET_PATH,
        help="Path to quality-ratchet.json",
    )
    sub = parser.add_subparsers(dest="cmd", required=True)

    sub.add_parser(
        "check-files",
        help="Check Rust file line limits, zero #[expect] attributes, and //! module docs.",
    )
    sub.add_parser(
        "check-docs",
        help="Check repo paths and symbol references in AGENTS.md, crates/game/README.md, and SKILL.md files.",
    )

    cov_parser = sub.add_parser("check-coverage", help="Check cargo llvm-cov JSON against floor.")
    cov_parser.add_argument("--crate", required=True, help="Crate key in coverage_floors (sim|game)")

    args = parser.parse_args()
    if args.cmd == "check-files":
        return cmd_check_files(args.config)
    if args.cmd == "check-docs":
        return cmd_check_docs()
    if args.cmd == "check-coverage":
        return cmd_check_coverage(args.config, args.crate)
    return 1


if __name__ == "__main__":
    sys.exit(main())
