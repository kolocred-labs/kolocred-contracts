#!/usr/bin/env python3
"""Fail CI if any Soroban contract publishes an event missing from docs/EVENTS.md."""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

def extract_published_events(contracts_dir: Path) -> dict[str, set[str]]:
    found: dict[str, set[str]] = {}
    for lib_rs in sorted(contracts_dir.glob("*/src/lib.rs")):
        cname = lib_rs.parent.parent.name
        src = lib_rs.read_text(encoding="utf-8")
        events = set(re.findall(r"(\w+)\s*\{[^}]*\}\s*\.publish\s*\(", src, re.S))
        found[cname] = events
    return found

def check_docs(contracts_dir: Path, doc_path: Path) -> list[str]:
    doc_text = doc_path.read_text(encoding="utf-8")
    missing = []
    for cname, events in extract_published_events(contracts_dir).items():
        for ev in sorted(events):
            if f"| `{ev}` |" not in doc_text:
                missing.append(f"{cname}:{ev}")
    return missing

def main() -> int:
    missing = check_docs(ROOT / "contracts", ROOT / "docs/EVENTS.md")
    if missing:
        print("ERROR: Undocumented contract events:", ", ".join(missing), file=sys.stderr)
        return 1
    total = sum(len(v) for v in extract_published_events(ROOT / "contracts").values())
    print(f"OK: all {total} published contract events are documented in docs/EVENTS.md")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
