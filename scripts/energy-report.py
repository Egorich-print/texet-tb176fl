#!/usr/bin/env python3
"""Turn a frontlight-energy run into the table the report carries.

`scripts/frontlight-energy.py` writes one JSON object per line: a `block`
record when a state starts, a `sample` record every `--interval` seconds and a
`summary` record when the block ends. This script reads that file and prints
(a) one row per block and (b) the off/on comparison, so the numbers in
`research/device/POWER-EXPERIMENT.md` can be re-derived instead of copied.

    python3 scripts/energy-report.py
    python3 scripts/energy-report.py --in research/device/uart/live/energy-blocks.jsonl
    python3 scripts/energy-report.py --markdown > block-table.md

Everything is computed from the `sample` records; the tool's own `summary`
records are only used as a cross-check and are reported when they disagree.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import sys

DEFAULT_IN = pathlib.Path("research/device/uart/live/energy-blocks.jsonl")


def load(path: pathlib.Path) -> list[dict]:
    if not path.is_file():
        print(f"no such file: {path}", file=sys.stderr)
        raise SystemExit(2)
    out: list[dict] = []
    for line in path.read_text(errors="replace").splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            out.append(json.loads(line))
        except json.JSONDecodeError:
            continue
    return out


def slope_per_hour(values: list[tuple[float, float]]) -> float | None:
    """Least-squares slope of y against x (x in seconds), scaled to per hour."""
    n = len(values)
    if n < 2:
        return None
    mean_x = sum(x for x, _ in values) / n
    mean_y = sum(y for _, y in values) / n
    num = sum((x - mean_x) * (y - mean_y) for x, y in values)
    den = sum((x - mean_x) ** 2 for x, _ in values)
    if den == 0:
        return None
    return (num / den) * 3600.0


def analyse(records: list[dict]) -> list[dict]:
    blocks: list[dict] = []
    current: dict | None = None
    for rec in records:
        kind = rec.get("kind")
        if kind == "block":
            current = {
                "label": rec.get("label", "?"),
                "requested": rec.get("requested_brightness"),
                "actual": rec.get("actual_brightness"),
                "started_at": rec.get("at"),
                "samples": [],
                "summary": None,
            }
            blocks.append(current)
        elif kind == "sample" and current is not None:
            current["samples"].append(rec)
        elif kind == "summary" and current is not None:
            current["summary"] = rec
    return blocks


def describe(block: dict) -> dict:
    samples = block["samples"]
    volts = [float(s["voltage_now_mv"]) for s in samples if s.get("voltage_now_mv") is not None]
    caps = [float(s["capacity"]) for s in samples if s.get("capacity") is not None]
    elapsed = [float(s["elapsed_s"]) for s in samples if s.get("elapsed_s") is not None]
    cpu = [float(s["cpu_busy_cs"]) for s in samples if s.get("cpu_busy_cs") is not None]
    wall = (max(elapsed) - min(elapsed)) if elapsed else 0.0
    up = [float(s["up_cs"]) for s in samples if s.get("up_cs") is not None]
    out = {
        "label": block["label"],
        "requested": block["requested"],
        "actual": block["actual"],
        "n": len(samples),
        "duration_s": wall,
        "v_mean": sum(volts) / len(volts) if volts else None,
        "v_min": min(volts) if volts else None,
        "v_max": max(volts) if volts else None,
        "v_slope_mv_h": slope_per_hour(list(zip(elapsed, volts))) if volts else None,
        "cap_first": caps[0] if caps else None,
        "cap_last": caps[-1] if caps else None,
        "cpu_busy_pct": (100.0 * (max(cpu) - min(cpu)) / 10000.0 / (wall / 100.0))
        if cpu and wall
        else None,
        "up_cs": (max(up) - min(up)) if up else None,
        "summary": block["summary"],
    }
    return out


def fmt(value: float | None, digits: int = 2, dash: str = "—") -> str:
    return dash if value is None else f"{value:.{digits}f}"


def markdown_table(rows: list[dict]) -> str:
    head = (
        "| block | front light | samples | V mean (mV) | V min…max (mV) | "
        "V slope (mV/h) | capacity % | CPU busy (% of wall) |"
    )
    sep = "|---|---|---|---|---|---|---|---|"
    lines = [head, sep]
    for r in rows:
        light = f"{r['actual'] if r['actual'] is not None else r['requested']}"
        cap = (
            "—"
            if r["cap_first"] is None
            else f"{r['cap_first']:.0f} → {r['cap_last']:.0f}"
        )
        vr = (
            "—"
            if r["v_min"] is None
            else f"{r['v_min']:.0f}…{r['v_max']:.0f}"
        )
        lines.append(
            f"| `{r['label']}` | {light} | {r['n']} | {fmt(r['v_mean'])} | {vr} | "
            f"{fmt(r['v_slope_mv_h'])} | {cap} | {fmt(r['cpu_busy_pct'], 3)} |"
        )
    return "\n".join(lines)


def comparison(rows: list[dict]) -> str:
    """Mean of the light-off blocks against the mean of the light-on blocks."""
    off = [r for r in rows if (r["actual"] or r["requested"] or 0) == 0]
    on = [r for r in rows if (r["actual"] or r["requested"] or 0) > 0]

    def mean(group: list[dict], key: str) -> float | None:
        vals = [g[key] for g in group if g[key] is not None]
        return sum(vals) / len(vals) if vals else None

    lines = ["", "| state | blocks | V mean (mV) | CPU busy (% of wall) |", "|---|---|---|---|"]
    for name, group in (("front light off", off), ("front light on", on)):
        if not group:
            lines.append(f"| {name} | — | — | — |")
            continue
        lines.append(
            f"| {name} | {len(group)} | {fmt(mean(group, 'v_mean'))} | "
            f"{fmt(mean(group, 'cpu_busy_pct'), 3)} |"
        )
    return "\n".join(lines)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--in", dest="path", type=pathlib.Path, default=DEFAULT_IN)
    ap.add_argument(
        "--markdown", action="store_true", help="print only the per-block table"
    )
    args = ap.parse_args(argv)

    records = load(args.path)
    blocks = analyse(records)
    if not blocks:
        print("no blocks in the file", file=sys.stderr)
        return 1
    rows = [describe(b) for b in blocks]

    table = markdown_table(rows)
    if args.markdown:
        print(table)
        return 0

    print(table)
    print(comparison(rows))

    mismatches = []
    for r in rows:
        s = r["summary"]
        if not s:
            continue
        if r["v_mean"] is not None and s.get("voltage_mean_mv") is not None:
            if abs(r["v_mean"] - float(s["voltage_mean_mv"])) > 0.5:
                mismatches.append(
                    f"{r['label']}: voltage mean {r['v_mean']:.2f} vs the tool's "
                    f"{float(s['voltage_mean_mv']):.2f} mV"
                )
        if r["n"] != s.get("samples"):
            mismatches.append(
                f"{r['label']}: {r['n']} samples vs the tool's {s.get('samples')}"
            )
    if mismatches:
        print("\ncross-check against the tool's own summaries — differences:", file=sys.stderr)
        for m in mismatches:
            print(f"  {m}", file=sys.stderr)
        return 1
    print("\ncross-check against the tool's own summaries: agreement")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
