#!/usr/bin/env python3
"""Tests for `x2b_map.py` — synthetic `.pst` files, no Logic needed.

Every preset here is built with `struct.pack` in the exact `GAMETSPP` envelope Logic writes, so
the tests exercise the same decoder path a real capture takes (including the Channel EQ-style
envelope that pads 51 floats into 236 bytes with an `x8PL` chunk trailer).

    python3 -m unittest test_x2b_map -v
"""

from __future__ import annotations

import json
import struct
import tempfile
import unittest
from pathlib import Path

import x2b_map


def write_pst(
    path: Path,
    values: list[float],
    *,
    flags: int = 0x123,
    version: int = 1,
    data_size: int | None = None,
    trailer: bytes = b"",
    file_size: int | None = None,
) -> None:
    """Write one `GAMETSPP` preset with `values` (the same envelope Logic writes)."""
    payload = b"".join(struct.pack("<f", float(value)) for value in values)
    declared = len(values) if data_size is None else data_size
    total = 24 + len(payload) + len(trailer) if file_size is None else file_size
    header = (
        struct.pack("<III", total, version, declared)
        + b"GAMETSPP"
        + struct.pack("<I", flags)
    )
    path.write_bytes(header + payload + trailer)


class X2bMapTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def unit_dir(self, name: str = "SilverVerb") -> Path:
        directory = self.root / name
        directory.mkdir(parents=True, exist_ok=True)
        return directory

    def test_control_maps_to_the_index_it_moved(self) -> None:
        unit = self.unit_dir()
        write_pst(unit / "X2B 00 default.pst", [0.0, 50.0, 20.0, 1.0])
        write_pst(unit / "X2B 03 size.pst", [0.0, 93.0, 20.0, 1.0])

        result = x2b_map.analyze(unit)
        self.assertEqual(len(result["units"]), 1)
        analysed = result["units"][0]
        self.assertEqual(analysed["slot_count"], 4)
        self.assertEqual(analysed["baselines"], ["X2B 00 default"])
        self.assertEqual(len(analysed["controls"]), 1)
        control = analysed["controls"][0]
        self.assertEqual(control["control"], "size")
        self.assertEqual(control["indices"], [1])
        move = control["moves"][0]
        self.assertEqual((move["index"], move["from"], move["to"]), (1, 50.0, 93.0))
        self.assertAlmostEqual(move["delta"], 43.0)
        self.assertEqual(analysed["never_claimed"], [0, 2, 3])
        self.assertEqual(analysed["ambiguous"], [])
        self.assertEqual(analysed["no_movement"], [])

    def test_an_index_claimed_by_two_presets_is_ambiguous(self) -> None:
        unit = self.unit_dir()
        write_pst(unit / "X2B 00 default.pst", [0.0, 50.0, 0.0])
        write_pst(unit / "X2B 01 size.pst", [0.0, 93.0, 0.0])
        write_pst(unit / "X2B 02 density.pst", [0.0, 11.0, 0.0])

        analysed = x2b_map.analyze(unit)["units"][0]
        self.assertEqual(
            analysed["ambiguous"],
            [{"index": 1, "controls": ["size", "density"]}],
        )
        # Both claims are still in the table, so a human sees the collision.
        self.assertEqual([c["control"] for c in analysed["controls"]], ["size", "density"])

    def test_a_preset_that_moved_nothing_is_flagged(self) -> None:
        unit = self.unit_dir()
        write_pst(unit / "X2B 00 default.pst", [0.0, 50.0])
        write_pst(unit / "X2B 00 studio-fet.pst", [1.0, 50.0])
        # Same as its baseline: the name/value asked for was already the default, or the row
        # did nothing. Either way the capture says so instead of pretending it mapped.
        write_pst(unit / "X2B 07 sync.pst", [1.0, 50.0])

        analysed = x2b_map.analyze(unit)["units"][0]
        self.assertEqual(analysed["no_movement"], ["X2B 07 sync"])
        self.assertEqual(analysed["controls"], [])
        # The first baseline's values are still readable for the table.
        self.assertEqual(analysed["baseline_values"], [0.0, 50.0])

    def test_the_closest_baseline_is_used_when_a_unit_has_several(self) -> None:
        """The Compressor's seven circuit-type baselines: diff a row against the one it began on."""
        unit = self.unit_dir("Compressor")
        write_pst(unit / "X2B 00 default.pst", [10.0, 10.0, 10.0])
        write_pst(unit / "X2B 00 vintage-fet.pst", [30.0, 30.0, 30.0])
        # Saved on top of Vintage FET: only threshold (index 2) moved.
        write_pst(unit / "X2B 02 threshold.pst", [30.0, 30.0, 9.0])

        analysed = x2b_map.analyze(unit)["units"][0]
        self.assertEqual(
            sorted(analysed["baselines"]), ["X2B 00 default", "X2B 00 vintage-fet"]
        )
        control = analysed["controls"][0]
        self.assertEqual(control["control"], "threshold")
        row = next(e for e in analysed["controls"] if e["control"] == "threshold")
        self.assertEqual(row["indices"], [2])
        # It must not have been diffed against the Platinum default.
        self.assertEqual(row["moves"][0]["from"], 30.0)

    def test_an_explicit_baseline_overrides_the_closest_one(self) -> None:
        unit = self.unit_dir("Compressor")
        write_pst(unit / "X2B 00 default.pst", [1.0, 1.0])
        write_pst(unit / "X2B 00 vintage-fet.pst", [2.0, 2.0])
        write_pst(unit / "X2B 02 threshold.pst", [1.0, 5.0])

        forced = x2b_map.analyze(unit, baseline="default")["units"][0]
        self.assertEqual(forced["controls"][0]["moves"][0]["from"], 1.0)
        self.assertEqual(forced["controls"][0]["indices"], [1])

        missing = x2b_map.analyze(unit, baseline="does-not-exist")["units"][0]
        self.assertTrue(any("no baseline matching" in n for n in missing["notes"]))

    def test_one_unit_with_circuit_type_subfolders(self) -> None:
        """Logic files `X2B 00 vintage-fet` under a subfolder; that is still one unit."""
        unit = self.unit_dir("Compressor")
        (unit / "Vintage FET").mkdir()
        write_pst(unit / "X2B 00 default.pst", [0.0, 0.0])
        write_pst(unit / "Vintage FET" / "X2B 00 vintage-fet.pst", [7.0, 7.0])
        write_pst(unit / "Vintage FET" / "X2B 03 ratio.pst", [7.0, 9.0])

        result = x2b_map.analyze(unit)
        self.assertEqual(len(result["units"]), 1)
        analysed = result["units"][0]
        self.assertEqual(analysed["unit"], "Compressor")
        self.assertEqual(sorted(analysed["baselines"]), ["X2B 00 default", "X2B 00 vintage-fet"])
        self.assertEqual(analysed["controls"][0]["control"], "ratio")

    def test_a_folder_of_unit_folders_is_split(self) -> None:
        root = self.root / "Plug-In Settings"
        root.mkdir()
        for name in ("SilverVerb", "Flanger"):
            (root / name).mkdir()
            write_pst(root / name / "X2B 00 default.pst", [0.0, 0.0])
            write_pst(root / name / "X2B 01 rate.pst", [0.0, 4.0])

        result = x2b_map.analyze(root)
        self.assertEqual([u["unit"] for u in result["units"]], ["Flanger", "SilverVerb"])
        for unit in result["units"]:
            self.assertEqual(unit["controls"][0]["indices"], [1])

    def test_alt_suffix_and_index_prefix_are_stripped_from_the_control(self) -> None:
        self.assertEqual(x2b_map.control_name("X2B 03 size-alt89"), "size")
        self.assertEqual(x2b_map.control_name("X2B-11-room-type"), "room-type")
        self.assertEqual(x2b_map.control_name("X2B 05 low-cut"), "low-cut")
        self.assertTrue(x2b_map.is_baseline("X2B 00 default"))
        self.assertTrue(x2b_map.is_baseline("x2b 00 studio-vca"))
        self.assertFalse(x2b_map.is_baseline("X2B 01 rate"))
        self.assertFalse(x2b_map.is_baseline("X2B 001 not-a-baseline"))

    def test_channel_eq_chunk_trailer_is_not_read_as_parameters(self) -> None:
        """Channel EQ writes 51 floats into a 236-byte envelope with an `x8PL` chunk trailer."""
        unit = self.unit_dir("Channel EQ")
        trailer = b"x8PL\x08\x00\x00\x00"
        values = [0.0] * 51
        values[2] = 20.0  # low cut frequency
        write_pst(
            unit / "X2B 00 default.pst",
            values,
            flags=0xEC,
            data_size=51,
            trailer=trailer,
        )
        moved = list(values)
        moved[2] = 234.0
        write_pst(
            unit / "X2B 02 low-cut.pst",
            moved,
            flags=0xEC,
            data_size=51,
            trailer=trailer,
        )

        analysed = x2b_map.analyze(unit)["units"][0]
        self.assertEqual(analysed["slot_count"], 51)
        self.assertEqual(analysed["controls"][0]["indices"], [2])
        self.assertEqual(analysed["controls"][0]["moves"][0]["to"], 234.0)
        self.assertNotIn(51, analysed["never_claimed"])

    def test_a_broken_preset_is_reported_not_fatal(self) -> None:
        unit = self.unit_dir()
        write_pst(unit / "X2B 00 default.pst", [0.0])
        (unit / "X2B 04 broken.pst").write_bytes(b"not a preset at all")
        write_pst(unit / "X2B 01 size.pst", [50.0])

        analysed = x2b_map.analyze(unit)["units"][0]
        self.assertEqual(len(analysed["bad_presets"]), 1)
        self.assertEqual(analysed["bad_presets"][0]["preset"], "X2B 04 broken")
        self.assertEqual(analysed["controls"][0]["control"], "size")

    def test_a_unit_with_only_baselines_reports_every_slot_unknown(self) -> None:
        unit = self.unit_dir()
        write_pst(unit / "X2B 00 default.pst", [0.0, 1.0, 2.0])
        analysed = x2b_map.analyze(unit)["units"][0]
        self.assertEqual(analysed["baselines"], ["X2B 00 default"])
        self.assertEqual(analysed["controls"], [])
        self.assertEqual(analysed["never_claimed"], [0, 1, 2])

    def test_a_missing_baseline_is_named_as_the_next_action(self) -> None:
        unit = self.unit_dir()
        write_pst(unit / "X2B 01 rate.pst", [0.0, 1.0])
        analysed = x2b_map.analyze(unit)["units"][0]
        self.assertTrue(any("X2B 00 baseline" in n for n in analysed["notes"]))
        self.assertEqual(analysed["baselines"], [])

    def test_json_and_markdown_carry_the_table(self) -> None:
        unit = self.unit_dir()
        write_pst(unit / "X2B 00 default.pst", [0.0, 50.0])
        write_pst(unit / "X2B 01 size.pst", [0.0, 93.0])
        result = x2b_map.analyze(unit)
        # JSON-safe (the field a future consumer reads). `schema` is the stability contract.
        encoded = json.dumps(result)
        self.assertEqual(result["schema"], 1)
        self.assertIn('"schema": 1', encoded)
        self.assertIn('"indices": [1]', encoded)
        self.assertIn('"controls"', encoded)
        # The markdown table is the shape a session pastes into the mapping table.
        table = []
        for unit_row in result["units"]:
            for control in unit_row["controls"]:
                table.append(
                    f"| {unit_row['unit']} | {control['control']} | "
                    f"{', '.join(map(str, control['indices']))} |"
                )
        self.assertEqual(table, ["| SilverVerb | size | 1 |"])

    def test_a_non_parameter_envelope_is_reported(self) -> None:
        """Space Designer's factory default is GAMETSPP version 5, not the float vector."""
        unit = self.unit_dir("Space Designer")
        write_pst(unit / "X2B 00 default.pst", [1.0, 2.0], flags=0xE7, version=5)
        analysed = x2b_map.analyze(unit)["units"][0]
        self.assertEqual(len(analysed["bad_presets"]), 1)
        self.assertIn("version 5", analysed["bad_presets"][0]["error"])
        # A version-1 unit next to it is unaffected.
        other = self.unit_dir("Chorus")
        write_pst(other / "X2B 00 default.pst", [1.0, 2.0])
        write_pst(other / "X2B 01 rate.pst", [1.0, 9.0])
        analysed = x2b_map.analyze(other)["units"][0]
        self.assertEqual(analysed["controls"][0]["indices"], [1])

    def test_a_single_pst_path_is_accepted(self) -> None:
        unit = self.unit_dir()
        write_pst(unit / "X2B 00 default.pst", [0.0, 1.0])
        write_pst(unit / "X2B 01 rate.pst", [3.0, 1.0])
        result = x2b_map.analyze(unit / "X2B 01 rate.pst")
        self.assertEqual(result["units"][0]["unit"], "X2B 01 rate")


if __name__ == "__main__":
    unittest.main()
