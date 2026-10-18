#!/usr/bin/env python3
"""Keep the full research inventory visible without claiming completed FL parity."""
import json
from pathlib import Path

root = Path(__file__).resolve().parents[1]
source = json.loads((root / "docs/manual-feature-inventory.json").read_text())
initial = {
    "PR-001", "PR-002", "PR-003", "PR-004", "PR-005", "PR-006", "PR-007", "PR-008", "PR-009", "PR-010",
    "PR-011", "PR-013", "PR-014", "PR-015", "PR-016", "PR-019", "PR-021", "PR-024", "PR-025", "PR-027",
    "PR-028", "PR-030", "PR-031", "PR-032", "PR-033", "PR-051", "PR-053", "PR-054", "PR-056", "PR-059",
    "PR-063", "PR-064", "PR-065", "PR-066", "CR-001", "CR-002", "CR-003", "CR-004", "CR-005", "CR-007",
    "CR-008", "CR-015", "CR-021", "CR-030", "CR-034", "CR-042", "INT-001", "INT-002", "INT-004", "INT-008"
}
model_only = {"PR-055", "PR-057", "PR-058", "PR-067", "CR-032"}
notes = {
    "PR-024": "FL-default key mappings and remapping UI are initial. Modifier gestures and host focus need reference tests.",
    "PR-031": "Initial numeric chopper settings, not full FL score-template Chopper parity.",
    "PR-032": "Initial arpeggiation transform, not full FL specialized score-preset behavior.",
    "PR-051": "SMF export implemented; MIDI import/clipboard/drop completion remains.",
    "PR-064": "Native pitch/sample slide implementation with headless tests; tempo-change and source-position chase remain.",
    "PR-065": "Native chord-top and color-group slide behavior unit-tested; side-by-side FL parity pending.",
    "PR-066": "Velocity/pan and Mod X/Y targets ramp; current Mod X/Y synthesis is not FL filter/resonance parity.",
    "PR-067": "Portamento flag preserved, complete transition renderer not implemented.",
    "CR-007": "Logical parent audio buses, not automated host mixer-track creation.",
    "CR-008": "Sample and trusted AU/VST3 loading; isolated scanning and broad compatibility pending.",
    "CR-030": "Root key model/resampling; full channel root/fine-pitch controls pending.",
    "INT-004": "Initial state/undo and export implementation; full interchange ecosystem and child-state migration pending."
}
features = []
for feature in source["features"]:
    fid = feature["id"]
    state = "initial_partial_implementation" if fid in initial else "model_only_or_destination_constrained" if fid in model_only else "planned_not_implemented"
    features.append({"id": fid, "title": feature["title"], "status": state,
                     "fl_reference_parity": "not_verified",
                     "notes": notes.get(fid, "Exact scope and pending details remain in the source manual inventory.")})
output = {"build": "0.1.0 engineering build toward version one", "feature_count": len(features),
          "mac_logic_validation": "not_run_in_linux_sandbox", "full_fl_parity": False,
          "central_receiver_sync": "not_implemented", "features": features}
(root / "docs/Feature-Status.json").write_text(json.dumps(output, indent=2) + "\n")
print(f"Tracked {len(features)} manual features; none marked verified FL parity.")
