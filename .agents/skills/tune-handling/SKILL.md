---
name: tune-handling
description: >-
  Workflow for tuning Porsche 911 GT3 Cup vehicle handling and powertrain
  parameters in `crates/sim/src/car/params.rs`. Use when adjusting grip,
  weight transfer, oversteer balance, braking, or steering response.
---

# Tune Handling Workflow

Use this procedure when modifying `CarParams` in `crates/sim/src/car/params.rs`
or related car physics in `crates/sim/src/car/`.

## Steps

1. **Capture baseline telemetry before editing**:
   - Run `./scripts/cargo.sh run -p sim --bin sim-bench -- --check-baseline`
     (or `--json`) to inspect current stock lap times, peak rear slip,
     oversteer peak slip, keyboard stability, and slide recovery against
     `bench-baseline.json`.
2. **Edit `CarParams` and clamp bounds**:
   - Update defaults in `CarParams` (`crates/sim/src/car/params.rs`), keeping
     `CarParams::sanitized` min/max clamp ranges consistent with any new or
     adjusted fields so JSON hot-reloads remain finite and bounded.
   - Check unit tests in `crates/sim/src/car/tests.rs` for any assertions on
     default handling behavior or oversteer thresholds.
3. **Verify physics invariants and telemetry**:
   - Run `./scripts/check.sh fast` (formatting, quality ratchet, `sim` tests,
     `sim-bench --check-baseline`, and `sim` clippy).
   - If the handling change is intentional and `sim-bench --check-baseline`
     reports expected metric shifts, update `bench-baseline.json` with
     `./scripts/cargo.sh run -p sim --bin sim-bench -- --update-baseline` and
     review the diff in `bench-baseline.json`.
   - Confirm clean bot laps stay near 0% off-track, slide recovery stays at
     27/27, and the oversteer stress test still exceeds 18 deg.
4. **Capture and inspect visual proof**:
   - Run `./scripts/record-proof.sh --scenario oversteer --poster proofs/oversteer.png`
     with `BypassSandbox: true` (required on macOS for headless Metal GPU
     rendering).
   - Inspect `proofs/oversteer.png` with `read_file` to verify slip behavior,
     skidmarks, tire smoke, and HUD `SLIP` bar response.
   - Include clickable links to the proof clip and poster in your final
     response.
