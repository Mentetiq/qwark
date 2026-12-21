#!/usr/bin/env python3
"""WCAG contrast check for replica/design/tokens.json (light) and tokens.dark.json.

    python replica/scripts/contrast.py

Prints one line per colour pair and rewrites contrast-report.txt and
contrast-report-dark.txt. Text pairs must reach AA 4.5:1; pairs marked "ui" in
tokens.json (borders and focus rings) must reach 3:1. Exit code 1 on failures.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

DESIGN = Path(__file__).resolve().parents[1] / "design"


def channel(value: float) -> float:
    value /= 255.0
    return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4


def luminance(color: str) -> float:
    text = color.lstrip("#")
    r, g, b = (int(text[i : i + 2], 16) for i in (0, 2, 4))
    return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)


def ratio(foreground: str, background: str) -> float:
    a, b = luminance(foreground), luminance(background)
    high, low = max(a, b), min(a, b)
    return (high + 0.05) / (low + 0.05)


def grade(value: float, ui: bool) -> str:
    if ui:
        return "AA" if value >= 3.0 else "FAIL"
    if value >= 7.0:
        return "AAA"
    if value >= 4.5:
        return "AA"
    return "FAIL"


def run(tokens_path: Path, pairs: list, report_path: Path, title: str) -> int:
    colors = json.loads(tokens_path.read_text(encoding="utf-8"))["color"]
    lines = [f"Qwark contrast report — {title} (WCAG 2.1, AA text 4.5:1, UI 3:1)", ""]
    failures = 0
    ui_count = 0
    for pair in pairs:
        fg, bg = pair[0], pair[1]
        ui = len(pair) > 2
        ui_count += 1 if ui else 0
        value = ratio(colors[fg], colors[bg])
        need = 3.0 if ui else 4.5
        label = grade(value, ui)
        if value < need:
            failures += 1
        lines.append(f"  {label:<4} {value:5.2f}:1  {fg:<24} on {bg:<16}")
    lines.append("")
    lines.append(
        f"{len(pairs) - ui_count} text pairs + {ui_count} UI pairs checked, {failures} failures."
    )
    report_path.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print("\n".join(lines))
    return failures


def main() -> int:
    tokens = json.loads((DESIGN / "tokens.json").read_text(encoding="utf-8"))
    dark = json.loads((DESIGN / "tokens.dark.json").read_text(encoding="utf-8"))
    light_fail = run(DESIGN / "tokens.json", tokens["pairs"], DESIGN / "contrast-report.txt", "light theme")
    dark_fail = run(DESIGN / "tokens.dark.json", dark["pairs"], DESIGN / "contrast-report-dark.txt", "dark theme")
    return 1 if (light_fail or dark_fail) else 0


if __name__ == "__main__":
    sys.exit(main())
