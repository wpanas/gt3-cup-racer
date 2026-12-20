#!/usr/bin/env python3
"""Code quality ratchet for gt3-cup-racer.

Enforces:
- Maximum line count per Rust source file (with grandfathered caps that can only shrink).
- Per-file budget of #[expect(...)] / #![expect(...)] attributes (can only shrink).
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


def strip_line_comments(text: str) -> str:
    """Removes // line comments so doc/comment examples are not counted as attributes."""
    lines = []
    for line in text.splitlines():
        idx = line.find("//")
        lines.append(line if idx == -1 else line[:idx])
    return "\n".join(lines)


def scan_rust_files() -> dict[str, tuple[int, int]]:
    """Returns {posix_rel_path: (line_count, expect_count)} for all crates/**/*.rs files."""
    results: dict[str, tuple[int, int]] = {}
    for path in sorted(CRATES_DIR.rglob("*.rs")):
        rel = path.relative_to(REPO_ROOT).as_posix()
        text = path.read_text(encoding="utf-8")
        line_count = len(text.splitlines())
        expect_count = len(EXPECT_PATTERN.findall(strip_line_comments(text)))
        results[rel] = (line_count, expect_count)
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
    file_line_caps: dict[str, int] = cfg.get("file_line_caps", {})
    expect_caps: dict[str, int] = cfg.get("expect_caps", {})

    scanned = scan_rust_files()
    errors: list[str] = []
    opportunities: list[str] = []

    for rel, (lines, expects) in scanned.items():
        line_cap = file_line_caps.get(rel, max_lines)
        if lines > line_cap:
            if rel in file_line_caps:
                errors.append(
                    f"file-size ratchet violation: {rel} has {lines} lines (frozen cap: {line_cap}). "
                    "Split the module instead of raising the cap."
                )
            else:
                errors.append(
                    f"file-size limit violation: {rel} has {lines} lines (max: {max_lines}). "
                    "Split into smaller modules."
                )
        elif rel in file_line_caps and lines < line_cap:
            opportunities.append(
                f"[ratchet-opportunity] {rel}: {lines} lines < cap {line_cap}"
            )

        expect_cap = expect_caps.get(rel, 0)
        if expects > expect_cap:
            errors.append(
                f"expect-budget violation: {rel} has {expects} #[expect(...)] attributes (cap: {expect_cap}). "
                "Fix the lint cleanly instead of adding #[expect]."
            )
        elif expects < expect_cap:
            opportunities.append(
                f"[ratchet-opportunity] {rel}: {expects} #[expect(...)] < cap {expect_cap}"
            )

    for rel in sorted(set(file_line_caps) - set(scanned)):
        errors.append(
            f"stale file_line_caps entry: {rel} does not exist. Run `python3 scripts/quality-ratchet.py tighten`."
        )
    for rel in sorted(set(expect_caps) - set(scanned)):
        errors.append(
            f"stale expect_caps entry: {rel} does not exist. Run `python3 scripts/quality-ratchet.py tighten`."
        )

    for hint in opportunities:
        print(hint)
    if opportunities:
        print("[ratchet-opportunity] Run `python3 scripts/quality-ratchet.py tighten` to lock in lower caps.")

    if errors:
        for err in errors:
            print(f"error: {err}", file=sys.stderr)
        return 1

    print(
        f"[quality-ratchet] {len(scanned)} Rust files OK "
        f"(default max {max_lines} lines, {len(file_line_caps)} grandfathered files, "
        f"{sum(expect_caps.values())} grandfathered #[expect] attributes)."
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


def cmd_tighten(ratchet_path: Path) -> int:
    cfg = load_ratchet(ratchet_path)
    max_lines = int(cfg["max_file_lines"])
    old_line_caps: dict[str, int] = cfg.get("file_line_caps", {})
    old_expect_caps: dict[str, int] = cfg.get("expect_caps", {})

    scanned = scan_rust_files()
    new_line_caps: dict[str, int] = {}
    new_expect_caps: dict[str, int] = {}

    for rel, cap in sorted(old_line_caps.items()):
        if rel not in scanned:
            continue
        lines, _ = scanned[rel]
        tightened = min(cap, lines)
        if tightened > max_lines:
            new_line_caps[rel] = tightened

    for rel, cap in sorted(old_expect_caps.items()):
        if rel not in scanned:
            continue
        _, expects = scanned[rel]
        tightened = min(cap, expects)
        if tightened > 0:
            new_expect_caps[rel] = tightened

    cfg["file_line_caps"] = new_line_caps
    cfg["expect_caps"] = new_expect_caps
    ratchet_path.write_text(json.dumps(cfg, indent=2) + "\n", encoding="utf-8")
    print(
        f"[quality-ratchet] tightened: {len(new_line_caps)} file_line_caps, "
        f"{sum(new_expect_caps.values())} total expect_caps across {len(new_expect_caps)} files."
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

    sub.add_parser("check-files", help="Check Rust file line limits and #[expect] budgets.")

    cov_parser = sub.add_parser("check-coverage", help="Check cargo llvm-cov JSON against floor.")
    cov_parser.add_argument("--crate", required=True, help="Crate key in coverage_floors (sim|game)")

    sub.add_parser("tighten", help="Lower file_line_caps and expect_caps when files shrink.")

    args = parser.parse_args()
    if args.cmd == "check-files":
        return cmd_check_files(args.config)
    if args.cmd == "check-coverage":
        return cmd_check_coverage(args.config, args.crate)
    if args.cmd == "tighten":
        return cmd_tighten(args.config)
    return 1


if __name__ == "__main__":
    sys.exit(main())
