import importlib.util
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SPEC = importlib.util.spec_from_file_location("check_events_doc", ROOT / "scripts/check-events-doc.py")
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)

class TestCheckEventsDoc(unittest.TestCase):
    def test_current_repo_has_zero_missing_events(self):
        events = MOD.extract_published_events(ROOT / "contracts")
        self.assertEqual(set(events.keys()), {"record", "circle", "factory"})
        self.assertGreaterEqual(sum(len(v) for v in events.values()), 18)
        self.assertEqual(MOD.check_docs(ROOT / "contracts", ROOT / "docs/EVENTS.md"), [])

    def test_detects_undocumented_event_drift(self):
        with tempfile.TemporaryDirectory() as td:
            cdir = Path(td) / "contracts/demo/src"
            cdir.mkdir(parents=True)
            (cdir / "lib.rs").write_text("GhostEvent { x: 1 }.publish(&env);")
            doc = Path(td) / "EVENTS.md"
            doc.write_text("| `OtherEvent` | a | b | c |\n")
            self.assertEqual(MOD.check_docs(Path(td) / "contracts", doc), ["demo:GhostEvent"])

if __name__ == "__main__":
    unittest.main()
