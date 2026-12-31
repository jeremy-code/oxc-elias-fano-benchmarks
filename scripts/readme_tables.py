"""Generate Markdown benchmark tables for README.md from results/<target-triple>/benchmark_results.json.

Used by cogapp (https://cog.readthedocs.io/) via `just readme` or `cog -r README.md`.
"""

from __future__ import annotations

import json
import math
from pathlib import Path
from typing import Any

RESULTS_DIR = Path(__file__).resolve().parent.parent / "results"

# Friendly display labels and preferred ordering for known Rust target triples.
TARGET_LABELS: dict[str, str] = {
    "aarch64-apple-darwin": "**ARM64 Default** (`aarch64-apple-darwin`)",
    "x86_64-unknown-linux-gnu": "**x86-64 Default** (`x86_64-unknown-linux-gnu`, SSE2)",
}
TARGET_ORDER: list[str] = list(TARGET_LABELS.keys())


def load_report(target_triple: str) -> dict[str, Any]:
    path = RESULTS_DIR / target_triple / "benchmark_results.json"
    with path.open("r", encoding="utf-8") as f:
        return json.load(f)


def discover_reports() -> list[tuple[str, dict[str, Any]]]:
    found: dict[str, dict[str, Any]] = {}
    if RESULTS_DIR.is_dir():
        for json_path in sorted(RESULTS_DIR.glob("*/benchmark_results.json")):
            triple = json_path.parent.name
            with json_path.open("r", encoding="utf-8") as f:
                found[triple] = json.load(f)

    ordered: list[tuple[str, dict[str, Any]]] = []
    for triple in TARGET_ORDER:
        if triple in found:
            ordered.append((triple, found.pop(triple)))
    for triple in sorted(found):
        ordered.append((triple, found[triple]))
    return ordered


def _geomean(values: list[float]) -> float:
    return math.exp(sum(math.log(v) for v in values) / len(values))


def _fmt_ratio(ratio: float, *, decimals: int = 2, bold_below: float = 0.90) -> str:
    text = f"{ratio:.{decimals}f}×"
    if round(ratio, decimals) < bold_below:
        return f"**{text}**"
    return text


def _target_label(triple: str) -> str:
    return TARGET_LABELS.get(triple, f"**`{triple}`**")


def _render_table(headers: list[str], rows: list[list[str]]) -> str:
    lines = [
        "| " + " | ".join(headers) + " |",
        "| " + " | ".join(["-----"] * len(headers)) + " |",
    ]
    for row in rows:
        lines.append("| " + " | ".join(row) + " |")
    return "\n".join(lines)


def _summary_row(label: str, fixtures: list[dict[str, Any]]) -> list[str]:
    non_ascii = [fx for fx in fixtures if fx["stats"]["non_ascii_chars"] > 0]
    return [
        label,
        _fmt_ratio(_geomean([fx["build"]["ratio"] for fx in fixtures]), decimals=3, bold_below=1.00),
        _fmt_ratio(
            _geomean([fx["ascending_lookup_per_op"]["ratio"] for fx in non_ascii]),
            decimals=3,
            bold_below=1.00,
        ),
        _fmt_ratio(
            _geomean([fx["ast_spans_convert_total"]["ratio"] for fx in non_ascii]),
            decimals=3,
            bold_below=1.00,
        ),
        _fmt_ratio(
            _geomean([fx["random_converter_per_op"]["ratio"] for fx in non_ascii]),
            decimals=3,
            bold_below=1.00,
        ),
        _fmt_ratio(
            _geomean([fx["random_stateless_per_op"]["ratio"] for fx in non_ascii]),
            decimals=3,
            bold_below=1.00,
        ),
        _fmt_ratio(
            _geomean([fx["reverse_random_per_op"]["ratio"] for fx in non_ascii]),
            decimals=3,
            bold_below=1.00,
        ),
        _fmt_ratio(
            _geomean([fx["e2e_parse_and_convert_total"]["ratio"] for fx in fixtures]),
            decimals=3,
            bold_below=1.00,
        ),
    ]


def _fmt_bytes(num_bytes: int) -> str:
    if num_bytes >= 1_000_000:
        return f"{num_bytes / 1_000_000:.2f} MB"
    if num_bytes >= 1_000:
        return f"{num_bytes / 1_000:.1f} KB"
    return f"{num_bytes:,} B"


def _fmt_pct_range(pcts: list[float]) -> str:
    lo = min(pcts)
    hi = max(pcts)
    hi_str = "100%" if hi >= 99.95 else f"{hi:.1f}%"
    return f"{lo:.1f}%–{hi_str}"


def _memory_summary_row(label: str, fixtures: list[dict[str, Any]]) -> list[str]:
    live_main = sum(fx["memory_baseline"]["live_heap_bytes"] for fx in fixtures)
    live_ef = sum(fx["memory_elias_fano"]["live_heap_bytes"] for fx in fixtures)
    peak_main = sum(fx["memory_baseline"]["peak_heap_bytes"] for fx in fixtures)
    peak_ef = sum(fx["memory_elias_fano"]["peak_heap_bytes"] for fx in fixtures)

    live_pcts = [
        (1.0 - fx["memory_elias_fano"]["live_heap_bytes"] / fx["memory_baseline"]["live_heap_bytes"]) * 100.0
        for fx in fixtures
        if fx["memory_baseline"]["live_heap_bytes"] > 0
    ]
    peak_pcts = [
        (1.0 - fx["memory_elias_fano"]["peak_heap_bytes"] / fx["memory_baseline"]["peak_heap_bytes"]) * 100.0
        for fx in fixtures
        if fx["memory_baseline"]["peak_heap_bytes"] > 0
    ]

    live_red = (1.0 - live_ef / live_main) * 100.0
    peak_red = (1.0 - peak_ef / peak_main) * 100.0
    live_factor = live_main / live_ef
    peak_factor = peak_main / peak_ef

    return [
        label,
        f"{_fmt_bytes(live_main)} → {_fmt_bytes(live_ef)} (**{live_factor:.1f}×**)",
        f"**-{live_red:.1f}%** ({_fmt_pct_range(live_pcts)})",
        f"{_fmt_bytes(peak_main)} → {_fmt_bytes(peak_ef)} (**{peak_factor:.1f}×**)",
        f"**-{peak_red:.1f}%** ({_fmt_pct_range(peak_pcts)})",
    ]


def memory_summary_table() -> str:
    reports = discover_reports()
    if not reports:
        raise RuntimeError(f"No benchmark_results.json files found under {RESULTS_DIR}")
    _, data = reports[0]
    fixtures = data["fixtures"]

    headers = [
        "Fixture Slice",
        "Sustained (Live) Heap (`main` → `EF`)",
        "Live Reduction",
        "Peak Build Heap (`main` → `EF`)",
        "Peak Reduction",
    ]
    groups = [
        ("OxcExisting", "`oxc` existing"),
        ("RealWorld", "Real-world"),
        ("Synthetic", "Synthetic"),
    ]
    n_all = len(fixtures)
    n_na = sum(1 for fx in fixtures if fx["stats"]["non_ascii_chars"] > 0)
    rows: list[list[str]] = [
        _memory_summary_row(f"**All ({n_all} / {n_na})**", fixtures),
    ]
    for group_key, group_label in groups:
        subset = [fx for fx in fixtures if fx["group"] == group_key]
        if not subset:
            continue
        s_all = len(subset)
        s_na = sum(1 for fx in subset if fx["stats"]["non_ascii_chars"] > 0)
        count_str = f"{s_all}" if s_all == s_na else f"{s_all} / {s_na}"
        rows.append(_memory_summary_row(f"↳ {group_label} ({count_str})", subset))
    return _render_table(headers, rows)


def executive_summary_table() -> str:
    reports = discover_reports()
    if not reports:
        raise RuntimeError(f"No benchmark_results.json files found under {RESULTS_DIR}")

    headers = [
        "Platform & Fixture Slice",
        "Build",
        "AscLookup",
        "AST Convert",
        "RandConv",
        "RandStateless",
        "RevRand",
        "E2E Parse+Conv",
    ]
    groups = [
        ("OxcExisting", "`oxc` existing"),
        ("RealWorld", "Real-world"),
        ("Synthetic", "Synthetic"),
    ]
    rows: list[list[str]] = []
    for triple, data in reports:
        fixtures = data["fixtures"]
        n_all = len(fixtures)
        n_na = sum(1 for fx in fixtures if fx["stats"]["non_ascii_chars"] > 0)
        rows.append(_summary_row(f"{_target_label(triple)} — All ({n_all} / {n_na})", fixtures))
        for group_key, group_label in groups:
            subset = [fx for fx in fixtures if fx["group"] == group_key]
            if not subset:
                continue
            s_all = len(subset)
            s_na = sum(1 for fx in subset if fx["stats"]["non_ascii_chars"] > 0)
            count_str = f"{s_all}" if s_all == s_na else f"{s_all} / {s_na}"
            rows.append(_summary_row(f"↳ {group_label} ({count_str})", subset))
    return _render_table(headers, rows)


def oxc_complicated_table() -> str:
    _, data = discover_reports()[0]
    oxc_fixtures = [fx for fx in data["fixtures"] if fx["group"] == "OxcExisting"]
    headers = [
        "`TestFiles::complicated()` Fixture",
        "Size (Bytes)",
        "Non-ASCII Chars",
        "Non-ASCII Bytes",
        "Byte Density",
        "UTF-16 Deltas",
        "Populates `SKIP_QUANTUM` (256)?",
    ]
    rows: list[list[str]] = []
    for fx in oxc_fixtures:
        name = fx["id"].removeprefix("oxc/")
        label = f"`{name}` *(sole `bench_estree` file)*" if name == "checker.ts" else f"`{name}`"
        st = fx["stats"]
        deltas = st["utf16_delta_total"]
        if st["non_ascii_chars"] == 0:
            quanta = "No (pure ASCII)"
        elif deltas < 256:
            quanta = "No"
        else:
            q = deltas // 256
            prefix = "Barely" if q <= 4 else "Minimal" if q <= 16 else "Yes"
            unit = "quantum" if q == 1 else "quanta"
            quanta = f"{prefix} ({q} {unit})"
        rows.append(
            [
                label,
                f"{st['size_bytes']:,}",
                f"{st['non_ascii_chars']:,}",
                f"{st['non_ascii_bytes']:,}",
                f"{st['non_ascii_byte_pct']:.3f}%",
                f"{deltas:,}",
                quanta,
            ]
        )
    return _render_table(headers, rows)


def memory_table() -> str:
    _, data = discover_reports()[0]
    headers = [
        "Fixture",
        "Size (B)",
        "Non-ASCII Chars",
        "UTF-16 Deltas",
        "`main` Live Heap (B)",
        "`EF` Live Heap (B)",
        "Heap Savings",
        "`main` Peak Heap (B)",
        "`EF` Peak Heap (B)",
        "Allocs (`main`/`EF`)",
    ]
    rows: list[list[str]] = []
    for fx in data["fixtures"]:
        st = fx["stats"]
        mb = fx["memory_baseline"]
        me = fx["memory_elias_fano"]
        savings = (1.0 - me["live_heap_bytes"] / mb["live_heap_bytes"]) * 100.0 if mb["live_heap_bytes"] else 0.0
        rows.append(
            [
                f"`{fx['id']}`",
                f"{st['size_bytes']:,}",
                f"{st['non_ascii_chars']:,}",
                f"{st['utf16_delta_total']:,}",
                f"{mb['live_heap_bytes']:,}",
                f"{me['live_heap_bytes']:,}",
                f"**-{savings:.1f}%**",
                f"{mb['peak_heap_bytes']:,}",
                f"{me['peak_heap_bytes']:,}",
                f"{mb['alloc_count']} / {me['alloc_count']}",
            ]
        )
    return _render_table(headers, rows)


def compact_perf_table(target_triple: str) -> str:
    data = load_report(target_triple)
    headers = [
        "Fixture",
        "Build `main`/`EF` (µs, Ratio)",
        "AST Convert `main`/`EF` (µs, Ratio)",
        "RandConv `main`/`EF` (ns, Ratio)",
        "RevRand `main`/`EF` (ns, Ratio)",
        "E2E Ratio",
    ]
    rows: list[list[str]] = []
    for fx in data["fixtures"]:
        is_ascii = fx["stats"]["non_ascii_chars"] == 0
        b = fx["build"]
        a = fx["ast_spans_convert_total"]
        rc = fx["random_converter_per_op"]
        rr = fx["reverse_random_per_op"]
        e2e = fx["e2e_parse_and_convert_total"]

        build_col = f"{b['baseline_ns'] / 1e3:,.1f} / {b['elias_fano_ns'] / 1e3:,.1f} ({_fmt_ratio(b['ratio'])})"
        if is_ascii:
            ast_col = "0.0 / 0.0 (—)"
            rc_col = "—"
            rr_col = "—"
        else:
            ast_col = f"{a['baseline_ns'] / 1e3:,.1f} / {a['elias_fano_ns'] / 1e3:,.1f} ({_fmt_ratio(a['ratio'])})"
            rc_col = f"{rc['baseline_ns']:,.1f} / {rc['elias_fano_ns']:,.1f} ({_fmt_ratio(rc['ratio'])})"
            rr_col = f"{rr['baseline_ns']:,.1f} / {rr['elias_fano_ns']:,.1f} ({_fmt_ratio(rr['ratio'])})"

        rows.append(
            [
                f"`{fx['id']}`",
                build_col,
                ast_col,
                rc_col,
                rr_col,
                _fmt_ratio(e2e["ratio"]),
            ]
        )
    return _render_table(headers, rows)


def detailed_perf_table(target_triple: str) -> str:
    data = load_report(target_triple)
    headers = [
        "Fixture",
        "Build `main` (µs)",
        "Build `EF` (µs)",
        "Build Ratio",
        "AST Convert `main` (µs)",
        "AST Convert `EF` (µs)",
        "AST Ratio",
        "E2E Parse+Conv `main` (ms)",
        "E2E Parse+Conv `EF` (ms)",
        "E2E Ratio",
    ]
    rows: list[list[str]] = []
    for fx in data["fixtures"]:
        is_ascii = fx["stats"]["non_ascii_chars"] == 0
        b = fx["build"]
        a = fx["ast_spans_convert_total"]
        e2e = fx["e2e_parse_and_convert_total"]
        rows.append(
            [
                f"`{fx['id']}`",
                f"{b['baseline_ns'] / 1e3:,.1f}",
                f"{b['elias_fano_ns'] / 1e3:,.1f}",
                _fmt_ratio(b["ratio"]),
                "0.0" if is_ascii else f"{a['baseline_ns'] / 1e3:,.1f}",
                "0.0" if is_ascii else f"{a['elias_fano_ns'] / 1e3:,.1f}",
                "—" if is_ascii else _fmt_ratio(a["ratio"]),
                f"{e2e['baseline_ns'] / 1e6:,.2f}",
                f"{e2e['elias_fano_ns'] / 1e6:,.2f}",
                _fmt_ratio(e2e["ratio"]),
            ]
        )
    return _render_table(headers, rows)


def lookup_microbench_table(target_triple: str) -> str:
    data = load_report(target_triple)
    headers = [
        "Fixture",
        "Ascending `main`/`EF` (ns)",
        "Asc Ratio",
        "Random Stateless `main`/`EF` (ns)",
        "RandS Ratio",
        "Random Converter `main`/`EF` (ns)",
        "RandC Ratio",
        "Reverse Random `main`/`EF` (ns)",
        "RevR Ratio",
    ]
    rows: list[list[str]] = []
    for fx in data["fixtures"]:
        if fx["stats"]["non_ascii_chars"] == 0:
            continue
        asc = fx["ascending_lookup_per_op"]
        rs = fx["random_stateless_per_op"]
        rc = fx["random_converter_per_op"]
        rr = fx["reverse_random_per_op"]
        rows.append(
            [
                f"`{fx['id']}`",
                f"{asc['baseline_ns']:,.1f} / {asc['elias_fano_ns']:,.1f}",
                _fmt_ratio(asc["ratio"]),
                f"{rs['baseline_ns']:,.1f} / {rs['elias_fano_ns']:,.1f}",
                _fmt_ratio(rs["ratio"]),
                f"{rc['baseline_ns']:,.1f} / {rc['elias_fano_ns']:,.1f}",
                _fmt_ratio(rc["ratio"]),
                f"{rr['baseline_ns']:,.1f} / {rr['elias_fano_ns']:,.1f}",
                _fmt_ratio(rr["ratio"]),
            ]
        )
    return _render_table(headers, rows)
