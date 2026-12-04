#!/usr/bin/env python3
"""Fail when a contract's wasm is larger than its budget in size-budgets.json.

Run after `stellar contract build`. Standard library only.
"""
import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
WASM_DIR = ROOT / "target" / "wasm32v1-none" / "release"


def main() -> int:
    budgets = json.loads((ROOT / "size-budgets.json").read_text(encoding="utf-8"))["budgets"]
    built = {path.stem: path.stat().st_size for path in WASM_DIR.glob("*.wasm")}
    failures = []

    for name, limit in sorted(budgets.items()):
        size = built.get(name)
        if size is None:
            failures.append(f"{name}: no wasm found in {WASM_DIR}; run `stellar contract build` first")
            continue
        status = "ok" if size <= limit else "OVER BUDGET"
        print(f"{name:<20} {size:>7} / {limit:>7} bytes  {status}")
        if size > limit:
            failures.append(f"{name}: {size} bytes exceeds the budget of {limit} by {size - limit}")

    for name in sorted(set(built) - set(budgets)):
        failures.append(f"{name}: built but has no budget in size-budgets.json")

    for failure in failures:
        print(f"error: {failure}", file=sys.stderr)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
