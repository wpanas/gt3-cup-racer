#!/usr/bin/env python3
"""Per-track performance benchmark, scene-budget ratchet, and history tracker."""

from __future__ import annotations

import argparse
import functools
import gzip
import http.server
import json
import os
import pathlib
import platform
import shutil
import socketserver
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
from datetime import datetime, timezone
from typing import Any

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
PERF_DIR = REPO_ROOT / "perf"
BUDGET_BASELINE_PATH = PERF_DIR / "budget-baseline.json"
TIMING_BASELINE_PATH = PERF_DIR / "timing-baseline.json"
HISTORY_PATH = PERF_DIR / "history.jsonl"
ENV_SH = REPO_ROOT / "scripts" / "env.sh"
DIST_DIR = REPO_ROOT / "dist"

TRACK_IDS = ("stuttgart_cup_ring", "zandvoort")
WASM_SIZE_TOLERANCE_PCT = 1.0


def run_with_cache_lock(scope: str, cmd: str, capture: bool = False) -> subprocess.CompletedProcess[str]:
    wrapped = (
        f'set -euo pipefail; '
        f'GT3_DEFER_INVALIDATION=1 source "{ENV_SH}"; '
        f'gt3_with_cache_lock "{scope}" bash -c {json.dumps(f"set -euo pipefail; {cmd}")}'
    )
    return subprocess.run(
        ["bash", "-c", wrapped],
        cwd=REPO_ROOT,
        text=True,
        capture_output=capture,
        check=True,
    )


def get_cargo_target_dir() -> pathlib.Path:
    res = subprocess.run(
        ["bash", "-c", f'GT3_DEFER_INVALIDATION=1 source "{ENV_SH}"; printf "%s" "$CARGO_TARGET_DIR"'],
        cwd=REPO_ROOT,
        text=True,
        capture_output=True,
        check=True,
    )
    return pathlib.Path(res.stdout.strip())


def build_wasm_release() -> None:
    print("==> Building WebAssembly release bundle (trunk build --release)")
    run_with_cache_lock(
        "wasm-release",
        "RUSTFLAGS='' trunk build --release --cargo-profile wasm-release --dist dist --public-url ./",
    )


def measure_wasm_bytes() -> dict[str, int] | None:
    wasm_files = sorted(DIST_DIR.glob("*.wasm")) if DIST_DIR.is_dir() else []
    if not wasm_files:
        return None
    raw_total = 0
    gzip_total = 0
    for wf in wasm_files:
        data = wf.read_bytes()
        raw_total += len(data)
        gzip_total += len(gzip.compress(data, compresslevel=9))
    return {"raw_bytes": raw_total, "gzip_bytes": gzip_total}


def run_native_budget_only(tracks: list[str] | None = None) -> dict[str, Any]:
    dev_fast = "" if os.environ.get("CI") else "--features dev-fast"
    track_args = " ".join(f"--track {t}" for t in (tracks or []))
    with tempfile.NamedTemporaryFile(suffix=".json", delete=False) as tf:
        tmp_path = pathlib.Path(tf.name)
    try:
        cmd = f'cargo run -p game {dev_fast} --bin perf-bench -- --budget-only {track_args} --out "{tmp_path}"'
        run_with_cache_lock("debug", cmd)
        return json.loads(tmp_path.read_text())
    finally:
        tmp_path.unlink(missing_ok=True)


def run_native_timing(
    tracks: list[str] | None,
    duration: float | None,
    width: int,
    height: int,
) -> dict[str, Any]:
    print("==> Building native release perf-bench")
    run_with_cache_lock("release", "cargo build -p game --bin perf-bench --release")
    target_dir = get_cargo_target_dir()
    bin_path = target_dir / "release" / "perf-bench"
    with tempfile.NamedTemporaryFile(suffix=".json", delete=False) as tf:
        tmp_path = pathlib.Path(tf.name)
    try:
        args = [str(bin_path), "--width", str(width), "--height", str(height), "--out", str(tmp_path)]
        for t in tracks or []:
            args.extend(["--track", t])
        if duration is not None:
            args.extend(["--duration", str(duration)])
        print(f"==> Running native Metal benchmark ({width}x{height})")
        subprocess.run(args, cwd=REPO_ROOT, check=True)
        return json.loads(tmp_path.read_text())
    finally:
        tmp_path.unlink(missing_ok=True)


def find_chrome() -> str:
    candidates = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        shutil.which("google-chrome") or "",
        shutil.which("chromium") or "",
        shutil.which("chromium-browser") or "",
    ]
    for c in candidates:
        if c and pathlib.Path(c).exists():
            return c
    raise RuntimeError("Google Chrome / Chromium not found; required for WebGL2 benchmark")


def get_chrome_version(chrome_bin: str) -> str:
    try:
        res = subprocess.run([chrome_bin, "--version"], text=True, capture_output=True, check=True)
        return res.stdout.strip()
    except Exception:
        return "unknown"


class _PerfHTTPHandler(http.server.SimpleHTTPRequestHandler):
    report_event: threading.Event
    received_payload: list[dict[str, Any]]

    def log_message(self, format: str, *args: Any) -> None:
        pass

    def do_OPTIONS(self) -> None:
        self.send_response(204)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Methods", "POST, OPTIONS")
        self.send_header("Access-Control-Allow-Headers", "Content-Type")
        self.end_headers()

    def do_POST(self) -> None:
        if self.path != "/__perf_report":
            self.send_error(404)
            return
        length = int(self.headers.get("Content-Length", "0"))
        body = self.rfile.read(length)
        try:
            payload = json.loads(body.decode("utf-8"))
            self.received_payload.append(payload)
            self.report_event.set()
            self.send_response(204)
        except Exception as exc:
            print(f"Error decoding perf report POST: {exc}", file=sys.stderr)
            self.send_response(400)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.end_headers()


class _ThreadingHTTPServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True


def run_web_timing(
    tracks: list[str] | None,
    duration: float | None,
    width: int,
    height: int,
    web_vsync: bool = False,
) -> tuple[dict[str, Any], dict[str, int]]:
    build_wasm_release()
    wasm_bytes = measure_wasm_bytes()
    if wasm_bytes is None:
        raise RuntimeError("No .wasm artifact found in dist/ after trunk build --release")

    chrome_bin = find_chrome()
    browser_ver = get_chrome_version(chrome_bin)
    target_tracks = tracks if tracks else list(TRACK_IDS)

    report_event = threading.Event()
    received_payload: list[dict[str, Any]] = []

    class BoundHandler(_PerfHTTPHandler):
        pass

    BoundHandler.report_event = report_event
    BoundHandler.received_payload = received_payload

    handler = functools.partial(BoundHandler, directory=str(DIST_DIR))
    server = _ThreadingHTTPServer(("127.0.0.1", 0), handler)
    port = server.server_address[1]
    srv_thread = threading.Thread(target=server.serve_forever, daemon=True)
    srv_thread.start()

    results: dict[str, Any] = {}
    try:
        for track_id in target_tracks:
            report_event.clear()
            received_payload.clear()
            report_url = urllib.parse.quote(f"http://127.0.0.1:{port}/__perf_report", safe="")
            url = f"http://127.0.0.1:{port}/?bench=1&track={track_id}&report_url={report_url}"
            if duration is not None:
                url += f"&duration={duration}"

            with tempfile.TemporaryDirectory(prefix="gt3_chrome_perf_") as user_data_dir:
                cmd = [
                    chrome_bin,
                    "--headless=new",
                    f"--window-size={width},{height}",
                    "--force-device-scale-factor=1",
                    f"--user-data-dir={user_data_dir}",
                    "--autoplay-policy=no-user-gesture-required",
                    "--no-first-run",
                    "--no-default-browser-check",
                    "--disable-background-timer-throttling",
                    "--disable-renderer-backgrounding",
                    "--disable-backgrounding-occluded-windows",
                ]
                if not web_vsync:
                    cmd.extend(["--disable-frame-rate-limit", "--disable-gpu-vsync"])
                cmd.append(url)
                print(f"==> Running WebGL2 benchmark in Chrome ({width}x{height}) for {track_id}")
                proc = subprocess.Popen(
                    cmd,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
                try:
                    if not report_event.wait(timeout=240.0):
                        raise TimeoutError(f"Timed out waiting for WebGL2 benchmark report on {track_id}")
                finally:
                    proc.terminate()
                    try:
                        proc.wait(timeout=5.0)
                    except subprocess.TimeoutExpired:
                        proc.kill()
                        proc.wait()

            payload = received_payload[-1]
            payload.setdefault("environment", {})
            payload["environment"]["browser"] = browser_ver
            payload["environment"]["width"] = width
            payload["environment"]["height"] = height
            results[track_id] = payload
    finally:
        server.shutdown()
        server.server_close()

    return {"schema_version": 1, "tracks": results}, wasm_bytes


def build_budget_baseline_doc(
    budget_report: dict[str, Any],
    wasm_bytes: dict[str, int] | None,
) -> dict[str, Any]:
    tracks_out: dict[str, Any] = {}
    for track_id in sorted(budget_report["tracks"]):
        tracks_out[track_id] = budget_report["tracks"][track_id]["budget"]
    doc: dict[str, Any] = {
        "schema_version": 1,
        "tracks": tracks_out,
    }
    if wasm_bytes is not None:
        doc["wasm_bytes"] = wasm_bytes
    return doc


def compare_budget(
    actual_doc: dict[str, Any],
    baseline_doc: dict[str, Any],
) -> list[str]:
    failures: list[str] = []
    scalar_keys = (
        "entity_count",
        "mesh_entity_count",
        "unique_meshes",
        "unique_materials",
        "total_triangles",
        "total_vertices",
        "directional_lights",
        "point_lights",
        "spot_lights",
        "shadow_casting_lights",
        "image_count",
        "texture_memory_bytes",
    )

    for track_id, base_budget in baseline_doc.get("tracks", {}).items():
        act_budget = actual_doc.get("tracks", {}).get(track_id)
        if act_budget is None:
            failures.append(f"[{track_id}] missing from actual budget report")
            continue
        for key in scalar_keys:
            base_v = base_budget.get(key, 0)
            act_v = act_budget.get(key, 0)
            if act_v > base_v:
                failures.append(f"[{track_id}] {key}: {act_v} > baseline {base_v} (+{act_v - base_v})")

        for sub_name, base_sub in base_budget.get("by_subsystem", {}).items():
            act_sub = act_budget.get("by_subsystem", {}).get(sub_name, {})
            for sub_key in ("mesh_entities", "triangles", "vertices"):
                bv = base_sub.get(sub_key, 0)
                av = act_sub.get(sub_key, 0)
                if av > bv:
                    failures.append(
                        f"[{track_id}] by_subsystem.{sub_name}.{sub_key}: {av} > baseline {bv} (+{av - bv})"
                    )

    if "wasm_bytes" in baseline_doc and "wasm_bytes" in actual_doc:
        for key in ("raw_bytes", "gzip_bytes"):
            bv = baseline_doc["wasm_bytes"].get(key, 0)
            av = actual_doc["wasm_bytes"].get(key, 0)
            if bv > 0:
                limit = int(bv * (1.0 + WASM_SIZE_TOLERANCE_PCT / 100.0))
                if av > limit:
                    pct = ((av - bv) / bv) * 100.0
                    failures.append(
                        f"[wasm_bytes] {key}: {av} > {limit} (+{pct:.2f}%, tolerance {WASM_SIZE_TOLERANCE_PCT}%)"
                    )

    return failures


def print_budget_table(actual_doc: dict[str, Any]) -> None:
    print("\n=== Scene Budget Summary ===")
    header = f"{'Track':<20} {'Meshes':>7} {'Tris':>9} {'Verts':>9} {'Mats':>5} {'Lights':>7} {'TexMB':>7}"
    print(header)
    print("-" * len(header))
    for track_id, b in sorted(actual_doc.get("tracks", {}).items()):
        lights = b["directional_lights"] + b["point_lights"] + b["spot_lights"]
        tex_mb = b["texture_memory_bytes"] / (1024.0 * 1024.0)
        print(
            f"{track_id:<20} {b['mesh_entity_count']:>7} {b['total_triangles']:>9} "
            f"{b['total_vertices']:>9} {b['unique_materials']:>5} {lights:>7} {tex_mb:>7.2f}"
        )
    if "wasm_bytes" in actual_doc:
        wb = actual_doc["wasm_bytes"]
        print(
            f"WASM bundle: raw={wb['raw_bytes']:,} B ({wb['raw_bytes']/1024/1024:.2f} MiB), "
            f"gzip={wb['gzip_bytes']:,} B ({wb['gzip_bytes']/1024/1024:.2f} MiB)"
        )


def print_timing_comparison(
    platform_name: str,
    report: dict[str, Any],
    baseline_platform: dict[str, Any] | None,
) -> None:
    print(f"\n=== {platform_name.upper()} Frame Timing Summary ===")
    header = (
        f"{'Track':<20} {'FPS avg':>8} {'1% low':>8} {'avg ms':>8} "
        f"{'p95 ms':>8} {'p99 ms':>8} {'work ms':>8} {'Hitch%':>7} {'Load ms':>9} {'Delta':>9}"
    )
    print(header)
    print("-" * len(header))
    for track_id, t_rep in sorted(report.get("tracks", {}).items()):
        tm = t_rep["timings"]
        delta_str = "n/a"
        if baseline_platform and track_id in baseline_platform.get("tracks", {}):
            base_avg = baseline_platform["tracks"][track_id]["timings"].get("avg_ms", 0.0)
            if base_avg > 0.0:
                pct = ((tm["avg_ms"] - base_avg) / base_avg) * 100.0
                delta_str = f"{pct:+.1f}%"
        work_avg = tm.get("work_ms_avg", 0.0)
        hitch_pct = tm.get("dropped_20ms_pct", tm.get("dropped_16ms_pct", 0.0))
        print(
            f"{track_id:<20} {tm['fps_avg']:>8.1f} {tm['fps_1pct_low']:>8.1f} "
            f"{tm['avg_ms']:>8.2f} {tm['p95_ms']:>8.2f} {tm['p99_ms']:>8.2f} "
            f"{work_avg:>8.2f} {hitch_pct:>7.2f} {tm['startup_load_ms']:>9.0f} {delta_str:>9}"
        )


def cmd_budget(args: argparse.Namespace) -> int:
    wasm_bytes = None
    if args.with_wasm:
        build_wasm_release()
        wasm_bytes = measure_wasm_bytes()
    else:
        wasm_bytes = measure_wasm_bytes()

    report = run_native_budget_only()
    actual_doc = build_budget_baseline_doc(report, wasm_bytes)
    print_budget_table(actual_doc)

    if args.update_baseline:
        PERF_DIR.mkdir(parents=True, exist_ok=True)
        BUDGET_BASELINE_PATH.write_text(json.dumps(actual_doc, indent=2, sort_keys=True) + "\n")
        print(f"Updated {BUDGET_BASELINE_PATH.relative_to(REPO_ROOT)}")
        return 0

    if args.check_baseline:
        if not BUDGET_BASELINE_PATH.exists():
            print(f"Error: {BUDGET_BASELINE_PATH.relative_to(REPO_ROOT)} not found", file=sys.stderr)
            return 1
        baseline_doc = json.loads(BUDGET_BASELINE_PATH.read_text())
        failures = compare_budget(actual_doc, baseline_doc)
        if failures:
            print("\nScene budget regression detected:", file=sys.stderr)
            for f in failures:
                print(f"  - {f}", file=sys.stderr)
            print(
                "Hint: if intentional, run ./scripts/perf-bench.sh budget --update-baseline --with-wasm",
                file=sys.stderr,
            )
            return 1
        print("\n[PASS] Scene budget & WASM size within baseline.")
    return 0


def git_head_sha() -> str:
    try:
        res = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=REPO_ROOT, text=True, capture_output=True)
        return res.stdout.strip() or "unknown"
    except Exception:
        return "unknown"


def cmd_run(args: argparse.Namespace) -> int:
    tracks = args.track if args.track else None
    native_rep = None
    web_rep = None
    wasm_bytes = None

    if args.target in ("native", "all"):
        native_rep = run_native_timing(tracks, args.duration, args.width, args.height)
    if args.target in ("web", "all"):
        web_rep, wasm_bytes = run_web_timing(
            tracks, args.duration, args.width, args.height, web_vsync=args.web_vsync
        )

    existing_timing: dict[str, Any] = {}
    if TIMING_BASELINE_PATH.exists():
        existing_timing = json.loads(TIMING_BASELINE_PATH.read_text())

    if native_rep is not None:
        print_timing_comparison("native", native_rep, existing_timing.get("native"))
    if web_rep is not None:
        print_timing_comparison("web", web_rep, existing_timing.get("web"))

    if args.update_baseline:
        PERF_DIR.mkdir(parents=True, exist_ok=True)
        timing_doc = dict(existing_timing)
        timing_doc["schema_version"] = 1
        timing_doc["updated_at_utc"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        timing_doc["git_commit"] = git_head_sha()
        timing_doc["host"] = {"os": platform.system().lower(), "arch": platform.machine().lower()}
        if native_rep is not None:
            timing_doc["native"] = native_rep
        if web_rep is not None:
            timing_doc["web"] = web_rep
        if wasm_bytes is not None:
            timing_doc["wasm_bytes"] = wasm_bytes
        TIMING_BASELINE_PATH.write_text(json.dumps(timing_doc, indent=2, sort_keys=True) + "\n")
        print(f"\nUpdated {TIMING_BASELINE_PATH.relative_to(REPO_ROOT)}")

        if tracks is None:
            budget_source = native_rep or web_rep
            if budget_source is not None:
                budget_doc = build_budget_baseline_doc(budget_source, wasm_bytes)
                BUDGET_BASELINE_PATH.write_text(json.dumps(budget_doc, indent=2, sort_keys=True) + "\n")
                print(f"Updated {BUDGET_BASELINE_PATH.relative_to(REPO_ROOT)}")

    if args.record_history:
        PERF_DIR.mkdir(parents=True, exist_ok=True)
        entry: dict[str, Any] = {
            "timestamp_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "git_commit": git_head_sha(),
            "note": args.note or "",
        }
        if native_rep is not None:
            entry["native"] = {
                tid: rep["timings"] for tid, rep in native_rep["tracks"].items()
            }
        if web_rep is not None:
            entry["web"] = {
                tid: rep["timings"] for tid, rep in web_rep["tracks"].items()
            }
        if wasm_bytes is not None:
            entry["wasm_bytes"] = wasm_bytes
        with HISTORY_PATH.open("a", encoding="utf-8") as hf:
            hf.write(json.dumps(entry, sort_keys=True) + "\n")
        print(f"Appended run to {HISTORY_PATH.relative_to(REPO_ROOT)}")

    return 0


def cmd_report(args: argparse.Namespace) -> int:
    if not HISTORY_PATH.exists():
        print("No perf/history.jsonl entries yet.")
        return 0
    lines = [ln.strip() for ln in HISTORY_PATH.read_text().splitlines() if ln.strip()]
    entries = [json.loads(ln) for ln in lines[-args.last :]]
    print(f"=== Performance History (last {len(entries)} runs) ===")
    for e in entries:
        parts = [f"{e.get('timestamp_utc', '?')} ({e.get('git_commit', '?')})"]
        if e.get("note"):
            parts.append(f"[{e['note']}]")
        for plat in ("native", "web"):
            if plat in e:
                track_bits = [
                    f"{tid}:{tm['fps_avg']:.1f}fps/{tm['p95_ms']:.2f}ms"
                    for tid, tm in sorted(e[plat].items())
                ]
                parts.append(f"{plat}=({', '.join(track_bits)})")
        print(" | ".join(parts))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="GT3 Cup Racer performance benchmark tool")
    sub = parser.add_subparsers(dest="command", required=True)

    p_budget = sub.add_parser("budget", help="Run deterministic CPU scene budget & WASM size check")
    p_budget.add_argument("--check-baseline", action="store_true")
    p_budget.add_argument("--update-baseline", action="store_true")
    p_budget.add_argument("--with-wasm", action="store_true")

    p_run = sub.add_parser("run", help="Run native Metal and/or Chrome WebGL2 timing benchmarks")
    p_run.add_argument("--target", choices=("native", "web", "all"), default="all")
    p_run.add_argument("--track", action="append", help="Track id (repeatable; default all playable)")
    p_run.add_argument("--duration", type=float, help="Override sim duration in seconds (default: 1 full lap)")
    p_run.add_argument("--width", type=int, default=1920)
    p_run.add_argument("--height", type=int, default=1080)
    p_run.add_argument("--web-vsync", action="store_true", help="Keep Chrome 60Hz vsync enabled")
    p_run.add_argument("--update-baseline", action="store_true")
    p_run.add_argument("--record-history", action="store_true")
    p_run.add_argument("--note", default="")

    p_report = sub.add_parser("report", help="Show performance history trend")
    p_report.add_argument("--last", type=int, default=10)

    args = parser.parse_args()
    if args.command == "budget":
        return cmd_budget(args)
    if args.command == "run":
        return cmd_run(args)
    if args.command == "report":
        return cmd_report(args)
    return 1


if __name__ == "__main__":
    sys.exit(main())
