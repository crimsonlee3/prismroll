# Automation in a Logic `ProjectData` — the storage, measured

Status: **decoded for volume, pan and plug-in parameters.** Points are read; curve shapes and
the strip's automation mode are not (see "What is not decoded"). Written 2026-11-23 from
copies only; the hexdump below is from the **synthetic** fixture
`crates/prowave-logicx-import/tests/fixtures/SYNTHETIC_automation.logicx`, whose bytes are the
MIT-licensed LogicProFormatWriter donor plus hand-written records (no project of Traven's is in
the repo). Real-project measurements are counts, not bytes.

Reader: `crates/prowave-logicx-import/src/automation.rs`. Importer:
`apply_automation` in `crates/prowave-app/src/logic_project.rs`.

## The sequence: one per channel strip

Every mixer channel Logic can automate owns an **"Automation" sequence trio**, in this order:

| record | size | what it is |
|---|---|---|
| `qeSM` | 345 bytes | the sequence header; its name (`*Automation`) is a length-prefixed string at payload +0x10 (`0b 00` then `*Automation`) |
| `karT` | 36 bytes | a one-row track object for the sequence (no points) |
| `qSvE` | 36 + events | the event list: 16-byte points and a 16-byte end marker |

The trio is recognised by all three: a 345-byte `qeSM` whose first 0x60 payload bytes spell
`Automation`, followed immediately by `karT`, followed by `qSvE`. A file may hold dozens of
them — one per strip that has an automation list, **including empty ones**.

### Which strip owns a sequence: `qeSM` +0x10e

A `u32` at **record offset `+0x10e`** is the owning strip's **Environment channel slot**.

Every Environment object (`ivnE`) has a cluster index at `+0x08`; its high 16 bits are the
slot (`+0x08 >> 16`), and the same value is the `u16` at `+0x0a`. The sequence's owner field is
that slot. An arrange row (`karT`) also names the slot (`+0x2a >> 16`), and it is the reader's
[`Track::channel`](../../crates/prowave-logicx-import/src/song.rs). **So: owner == track channel.**
No UUID lookup is needed.

## A point: a 16-byte event

The event list starts at the `qSvE` payload (record +0x24); the payload length is the `u16` at
record `+0x1c`, as for every event sequence in the file.

```
+0   u8   status: 0x50 = the strip itself; 0x51+n = the plug-in in insert n (n is 1-based)
+1   3    flags that vary between saves (0x00 0x00 0x80 in the Captures, 0x40 0x91 0xc2 in a
          real project); not decoded, and nothing depends on them
+4   u32  position, little-endian: 38400 = bar 1, then 960 ticks per quarter note (PPQ)
+8   4    strip form:   00 00 00 <value>   (the value byte is at +0x0b)
          plug-in form: parameter position as u32 little-endian (0..=1 × 2^31)
+12  4    strip form:   <control> 00 00 <flag>  (control 7 = volume, 10 = pan; +0x0f is a
          per-point flag we do not use)
          plug-in form: the plug-in's parameter id (u32; an AU's AudioUnitParameterID)
+16       next event
```

The end marker is `f1 00 00 00 ff ff ff 3f 00…00`; the walk stops there. Logic sometimes writes
a plug-in point twice, one tick before bar 1 (`38399`) and at bar 1 (`38400`); the reader
clamps both to tick 0 and keeps one point per tick.

### Units

| lane | stored value | model value | conversion |
|---|---|---|---|
| volume (ctl 7) | fader byte, `0x5a` = 0 dB | dB | `fader_byte_to_db` (calibration below) |
| pan (ctl 10) | 0 = hard left, 64 = centre, 127 = hard right | −1..1 | `pan_byte_to_unit` |
| plug-in (0x51+n) | `u32 / 2^31` = position 0..1 | 0..1 | none needed |

**Fader calibration** (the reference converter's `OCUA_GATE_CALIBRATION`, measured on Logic
saves; `db, byte`): (−20.5, 0x1b), (−14.7, 0x26), (−13.4, 0x29), (−6.0, 0x3f), (−3.0, 0x4b),
(0.0, 0x5a), (3.0, 0x6a), (6.0, 0x7f). The points are exact, segments interpolate linearly,
byte 0 is silence (−96 dB), and below 0x1b the first segment is extended (byte 1 ≈ −34.2 dB).
The model's fader lane floors at −60 dB, so a project's deeper bytes arrive at the floor.

## Insert numbering

The event status is **0x50 + Logic's insert slot, 1-based**: `0x51` is the first insert,
`0x52` the second. The raw slot field in an insert record (`UCuA` +0x12) is a real Logic 11
save's **one-based slot + 1** (the first insert is `2`); LogicProFormatWriter fixtures write
`0` for the first insert. The importer tries both when it names the insert in the report.

## The lane record (`vEuA`, 88 bytes)

When a lane is *shown*, Logic adds an 88-byte `vEuA` record after the strip's `ivnE`. It is not
needed for the points; it carries the lane identity: type byte at **+0x0e** (`0x50` strip,
`0x51+n` insert) and a `u16` at **+0x12** that is the control byte for a strip lane (7/10) and
the plug-in parameter id for an insert lane (confirmed by diffing CAP-L10 against CAP-L12:
32 for Channel EQ Master Gain, 315 for Pro-Q 3 Output Level). Files with no automation shown
have none (test 3 has none).

## What the importer does with a plug-in lane (deferred binding)

The reader decodes a plug-in lane completely — insert slot, parameter id, points — but the app's
model addresses a parameter by its **index** (`AutoTarget::Fx { slot, param }`), and the index
is only known once the plug-in is loaded. An import must not load an Audio Unit (that is what
freezes the window for ~20 s), so the lane is kept, not guessed at:

1. Import stores it in `Automation::imported` (`model::ImportedFxLane`): the track, the insert's
   slot in our rack, the hosted plug-in's number, Logic's 1-based insert slot, the plug-in's
   parameter id and the points. The Import Report gets a line: `Track "…": insert 2 "Pro-Q 4"
   parameter 315 (34 points) not placed yet — binds when the plug-in is loaded`. A lane whose
   insert is one of our built-in effects, or whose insert could not be placed, is reported and
   not held (there is no id on our built-ins and no plug-in to ask).
2. Once a frame, `automation::tick` calls `bind_imported`: for each held lane whose insert is
   still the plug-in it was imported on, it asks the loaded instance for its parameter ids
   (`hosted_plugins::param_id`, backed by the AU's own `AudioUnitParameterID` list). If an index
   carries the lane's id, the lane moves onto `AutoTarget::Fx { slot, param }` with its points;
   if not, it stays held.
3. The report line is rewritten to name the parameter: `Track "…": insert 2 "FabFilter Pro-Q 4"
   automation bound to "Output Level" (34 points)`.

No id→index table is invented: the id is the join key the AU itself handed out, and a lane
whose id never appears stays reported with the id. A plug-in running in its own (sandbox)
process does not expose parameter ids yet, so its lanes stay held.

## Hexdump: the synthetic fixture's event list

`qeSM` record at `0x21fd2` (the donor's record; owner patched to `0x58`, Inst 1's channel):

```
0000  71 65 53 4d 05 00 17 00 00 00 18 00 00 00 ff ff   qeSM............
0010  ff ff ff ff ff ff 02 00 00 00 02 00 35 01 00 00   ............5...
0020  00 00 00 00 70 03 01 00 00 00 00 00 4a 00 00 00   ....p.......J...
0030  00 00 00 00 0b 00 2a 41 75 74 6f 6d 61 74 69 6f   ......*Automatio
…

owner u32 at +0x10e = 0x58
```

Its `qSvE` payload (128 bytes = 7 points + end marker):

```
0000  50 00 00 00 00 96 00 00 00 00 00 5a 07 00 00 00   fader, bar 1, 0 dB (0x5a)
0010  50 00 00 00 c0 99 00 00 00 00 00 4b 07 00 00 00   fader, bar 2, −3 dB (0x4b)
0020  50 00 00 00 80 9d 00 00 00 00 00 5a 07 00 00 00   fader, bar 3, 0 dB
0030  50 00 00 00 00 96 00 00 00 00 00 40 0a 00 00 00   pan, bar 1, centre (64)
0040  50 00 00 00 80 9d 00 00 00 00 00 00 0a 00 00 00   pan, bar 3, hard left (0)
0050  51 00 00 80 00 96 00 00 00 00 00 40 20 00 00 00   insert 1, bar 1, 0.5, param 32
0060  51 00 00 80 c0 99 00 00 00 00 00 60 20 00 00 00   insert 1, bar 2, 0.75, param 32
0070  f1 00 00 00 ff ff ff 3f 00 00 00 00 00 00 00 00   end marker
```

Position `00 96 00 00` = 38400 (bar 1), `c0 99 00 00` = 39360 (bar 2), `80 9d 00 00` = 40320
(bar 3) — 960 ticks apart. The insert value `00 00 00 40` = 0x40000000 = 0.5 × 2^31;
`00 00 00 60` = 0x60000000 = 0.75 × 2^31.

## What `test 3.logicx` actually contains (measured on a copy, 2026-11-23)

**No automation at all.** The copy's `ProjectData` (509,277 bytes, 697 records) holds **13
"Automation" sequences** — Stereo Out, Output 2 and the 11 arrange tracks — and **every one is
empty**: the `qSvE` payload is the 16-byte end marker only (`u16 +0x1c = 16`). There is not one
`0x50`/`0x51` event anywhere in the file (record payloads starting with `0x50`: 0), and no
`vEuA` lane record.

So, for the project the phase measured the importer on:

| automation kind | present? |
|---|---|
| track volume (ctl 7) | **no** — the list exists but holds no points |
| track pan (ctl 10) | **no** |
| mute (any strip control) | **no** — and no mute control byte has been seen in any sample |
| plug-in parameter (0x51+n) | **no** |

Six of the other 96 project copies in `~/Music/Logic` **do** hold points (measured on copies):
strip volume only (1 point), strip volume with a couple of pan points, and three with real
plug-in parameter lanes — 62, 633 and 9,717 points, on insert slots 1 and 3, with parameter ids
like 32, 315, 5, 0x40000005 and 0x0100005D. Those confirm the layout above; none of their bytes
are in the repo, and the automated projects are not the phase's test project.

## What is not decoded

- **The strip's automation mode** (Off/Read/Touch/Latch/Write). No sample shows a mode other
  than the default; the reader does not know where it is stored. The import leaves the model's
  default (`Read`), so a project saved in `Off` would play its lanes.
- **Curve shapes.** The events carry 16-byte points with flag bytes; no sample pairs a known
  curve with a known byte pattern. Points import as straight lines (`curve = 0`). The fader
  and pan lanes of a project drawn with curves will sound piecewise-linear.
- **Any strip control other than 7 and 10.** Mute, sends and the rest would use the same event
  form with a different control byte; no capture has one, so they are counted
  (`Automation::unknown_events`) and reported, never guessed.
- **Event statuses other than 0x50 and 0x51..=0x5f.** The real projects show occasional
  `0x00`-status 16-byte events next to the points; they are counted, not interpreted.

## Tickets left for the next session

Both are known gaps in the deferred binding, written down instead of worked around. Neither was
extended in this phase: the sandbox protocol and the engine's lane target are other crates.

1. **AU parameter index above 255 cannot bind.** The model's target is
   `AutoTarget::Fx { slot: u8, param: u8 }` (in `prowave-engine`), so a plug-in whose parameter
   sits past index 255 has no room for it. "Past index" is our index in the loaded AU's
   parameter list, not Logic's id: Logic's id is a `u32` and is kept whole. The binder refuses
   such a lane (`u8::try_from`), leaves it held and keeps it in the report — no truncation.
   Fixing it widens the engine's `param` to `u16` (mixer-agent's crate) or maps large indices
   onto a session table; it is a ticket, not an import workaround.
2. **A sandboxed Audio Unit exposes no parameter id.** `Instance::param_id` returns `None` for
   `Kind::Remote` (the process of its own), so that plug-in's lanes stay held and reported even
   after it loads. Fixing it adds the id to the sandbox protocol (`plugin-agent`'s crate): a
   message for "parameter id at index" and `RemoteInstance::param_id`. In-process AUs — the
   default — are unaffected.

A bound lane stays in the Import Report under "Could not be placed": that group records what
the import had to resolve as well as what it could not place, and the bound line names the
parameter (`… automation bound to "Output Level" (2 points)`). A quieter default would be a
filter on the report window, not a change to what the import recorded.

## Acceptance case, deferred

`All Angels C#min.logicx` is the mixed vector for the day Traven asks us to open that project
for real: 633 points, one fader lane plus two Audio Unit lanes on insert 1, parameter ids 5
(71 points) and 1073741829 (561 points), on the `Sum 1` strip. It is **not** an installed-AU
acceptance check to run on our own: the Mac's plug-in set is Traven's and the project is his,
and the fake-id tests already prove the join. Run it only with his say-so and his plug-ins
installed.
