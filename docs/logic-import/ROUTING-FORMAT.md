# Logic routing in `ProjectData` — what is stored, what we import, what we cannot

Phase item 5 (routing). Written against a **copy** of `~/Music/Logic/test 3.logicx`
(`/tmp/test3-routing.logicx`, deleted after the work) and the Logic 11 captures in
`fl2logic-ref/fixtures/logic-11-routing-captures-2026-11-02/` (read-only). No bytes from a
Logic project are committed; the fixture is written by
`crates/prowave-logicx-import/examples/make_synthetic_fixtures.rs`.

Reader: `crates/prowave-logicx-import/src/song.rs` (`Strip`, `Send`, `strip_sends`,
`read_strips`). Importer: `crates/prowave-app/src/logic_project.rs` (`apply_routing`,
`clear_aux_loops`, the Aux pass after the arrange-track loop).

## 1. The strip record (`OCuA`)

All record offsets below are from the start of the record (the 36-byte header is included);
`payload` offsets are `record - 0x24`, which is what `song.rs` uses. Measured on real Logic 11
saves: `test 3.logicx`, `CAP-L1`, `CAP-L2`, `CAP-L3`, `CAP-L10` (the captures one change each).

| Fact | Record | Payload | Values and proof |
|---|---|---|---|
| strip kind | `+0x28` | `+0x04` | `0x40` Audio, `0x41`/`0x49` Input, `0x42` Aux, `0x43` Instrument, `0x44`/`0x4c` Output, `0x45` Bus, `0x46` Master. `test 3` has 281 strips of these kinds plus 13 50-byte `OCuA` array markers (kind `0xff`, skipped). |
| active | `+0x3c`, `+0x3d` | `+0x18`, `+0x19` | `1,1` when the strip is in use. `test 3` Aux 1/Aux 2 are `0,0`; `CAP-L10` Aux 1/2/3 are `1,1`. The mixer pre-allocates Aux 1/Aux 2, Inputs and Outputs inactive. |
| name | `+0x60` | `+0x3c` | 16-byte NUL-padded; the mixer name is the `ivnE` name when the strip is linked. |
| **output** | `+0x80` | `+0x5c` | `0` = Stereo Out; **the bus number itself** (`5` is Bus 5); `0xffff` = No Output (every Input and Bus strip in both projects). |
| **Aux input** | `+0x82` | `+0x5e` | For an Aux: **the bus number it listens to** (`8` Bus 8, `18` Bus 18); `0`/`0xffff` = no input (inactive Aux, or an Aux with nothing assigned). On other kinds the same bytes are the recording input, not a bus. |
| strip array | `nCuA` header | | Logic's strip pool is a dense array; the strip ordinal used by the `UCuA` records is `record + 0x08 >> 16`. |

**Identity.** A track and its strip are matched by the Environment channel number, not by file
order: the `ivnE` object stores a 1-based channel number at the end of its name field
(`name_end`, `song.rs::environment_channel`), and the strip's ordinal is that number minus one
(commit `b8a9d68`). The fixture links by UUID; real Logic 11 links by number.

**Correction (2026-11-30): the bus fields are plain numbers.** The `0x10 + N` / `0x0f + N` /
`0x21 + N` bases above were measured on the reference converter's captures, which it wrote
itself — not on a save Logic wrote. Across the 33 projects in `~/Music/Logic` (142 send
records, every Aux input, every track output) the field holds the bus **number** directly:
outputs 5/6/7/8, Aux inputs 8/9/11/18, sends 2/10/12/21. Reading them with the old base
arithmetic dropped *every* send (142 of them) and left every Aux "listening to no bus", which
is why a Pro Wave import had no reverb returns and no bus feeds. The reader now reads the
number; `SYNTHETIC_routing.logicx` carries the same numbers.

**Bus strips are not channels.** Kind `0x45` (`Bus 1` … `Bus 256`) are routing definitions: they
have No Output, no fader of their own and never appear in the arrange. They are read as strips
but never become tracks. Our bus numbers are the same 1..=256 (`prowave_engine::MAX_BUSES`).

## 2. The send record (`UCuA`)

A send is **not** a field of the strip: it is its own `UCuA` record of exactly **80 bytes**
(44-byte payload), owned by the strip's ordinal. A plug-in insert uses the same tag but class 1
or 2; a send has class 0. One send per record; the record's slot orders them.

| Fact | Record | Payload | Value |
|---|---|---|---|
| record size | `+0x1c` | | `44` (record 80) — a send is recognised by this exact size |
| class | `+0x28` | `+0x04` | `0` (a plug-in is `1` or `2`) |
| magic | `+0x2e` | `+0x0a` | `0x1235` |
| owning strip | `+0x0c` | | ordinal `<< 16` |
| slot | `+0x12` | | `0`, `1`, … (send slots are their own space; a plug-in insert's raw slot is 1-based + 1 and starts at 2) |
| **destination** | `+0x38` | `+0x14` | **the bus number itself** (`2` = Bus 2, `10` = Bus 10) |
| **level** | `+0x35` | `+0x11` | Logic fader byte: `0` = −inf, `0x5a` = 0 dB, `0x7f` = +6 dB |
| level again | `+0x3f` | `+0x1b` | same byte as `+0x35` in every measured record |
| constant | `+0x40` | `+0x1c` | `0x40` in every measured record (donor and `CAP-L2`/`CAP-L3`); meaning unknown, not used |

Measured evidence: `CAP-L2` strip 2 slot 0, destination `0x23` (Bus 2), level `0x00` (−inf);
`CAP-L3` the same send at `0x5a` (0 dB); `routing-donors.bin` the same 80-byte record at slot 2,
destination `0x23`, level `0x5a`. Logic's own writer adds a second, empty `UCuA` (class 7) and a
slot table; neither is needed to read the send and neither is maintained by our fixture.

**Level → our knob.** The calibration points are the ones the reference converter measured
(0x1B −20.5 dB, 0x26 −14.7, 0x29 −13.4, 0x3F −6, 0x4B −3, 0x5A 0, 0x6A +3, 0x7F +6), straight
between them. Pro Wave's send knob is `send_gain(level) = 2·level²`, so
`level = sqrt(10^(dB/20) / 2)`: 0 dB is `0.7071`, −6 dB is `0.5006`, +6 dB is the top.

**Not decoded: pre/post.** The only byte that could carry the "eye" is the constant `0x40` at
`+0x40`; it does not change across the captures that turn the send up (`CAP-L2`→`CAP-L3`). A
pre-fader capture is owed. The reader reports `pre: None`, the importer places every send
post-fader and says so once in the Import Report; it never claims to have restored the flag.

## 3. What the project actually uses (`test 3.logicx`, copy)

Measured by `tests/song.rs::a_real_copy_of_test_3_uses_no_routing`:

```
test 3 (copy): 281 strips, 0 sends, 0 active aux, 0 strips with an output of their own
```

- 54 `UCuA` records, all plug-ins (classes 1/2/5/7); **no 80-byte class-0 record**: zero sends.
- Aux 1 and Aux 2: inactive (`0,0`), input `0xffff`; nothing feeds them.
- Every Audio/Instrument/Aux strip: output `0` (Stereo Out). Input/Bus strips: `0xffff`.
- No VCA strip kind (`0x47`/`0x4a` or any other) and no VCA assignment field is decoded; no
  group field is decoded. `test 3` has neither a VCA nor a group track.
- Side-chain: no channel-strip record carries a side-chain reference. A side-chain *source* is a
  property of the plug-in, saved inside its settings, not in the strip graph. `test 3`'s
  compressors show no evidence of one, and our model has no side-chain input to put one in.

So the real project proves the **empty** case: routing import must leave a flat project flat.

## 4. What we import

- **Output**: `Strip::output_bus()` → `Track.output` (`0` = Stereo Out, N = Bus N). `0xffff`
  ("No Output") has no Pro Wave equivalent and is reported; an unknown code is reported.
- **Aux strips**: every *active* Aux strip becomes a `TrackKind::Aux` track. One that Logic gave
  an arrange track is imported in the track loop (the strip kind decides `Aux`, not the row's
  region kind); one with no arrange track is appended after the arrange tracks in strip order.
  `Track.aux_bus` is the bus it listens to. Its effect rack is applied with the same matcher the
  arrange tracks use.
- **Aux → bus**: `Track.output` is set for an Aux too. The engine orders the Aux strips by bus
  dependency (`prowave-engine/src/core.rs::sort_strips`) so the feeding Aux runs before the one
  listening, and `Route::sanitized` keeps the output (`prowave-engine/src/routing.rs`). A loop
  is cleared at import (`clear_aux_loops`) and again defensively by the engine; every looped
  strip is named in the report.
- **Sends**: `Send.bus` → `SendSlot.bus`, `Send::level_db()` → `SendSlot.level`, slot order kept,
  at most `MAX_SENDS` (8). A send to a bus no Aux listens for is a bus only a plug-in side chain
  could use; it is routed faithfully (inaudible at the master, as in Logic) and named in the
  report as a side-chain feed we cannot connect.
- **Aux sends** are still not expressible: `engine_sync::route_of` deliberately drops an Aux's
  sends ("a loop through the buses would never end"), and the mixer hides the send rack for an
  Aux. They are reported, not silently dropped.

## 5. What we still cannot hold

| Logic | Why | Where |
|---|---|---|
| pre/post-fader send flag | not decoded from the save (one capture owed) | `song.rs::Send::pre` is `None`; report says so |
| a plug-in side-chain input | no model field, no engine path. A side-chain *feed* (send to an unheard bus) is routed and reported | `prowave-app/src/model.rs` (no field), `prowave-plugin-host/src/lib.rs` ("side-chains not done") |
| an Aux that sends | `route_of` drops Aux sends; the mixer has no send rack on an Aux | `prowave-app/src/engine_sync.rs` |
| VCA and mix groups | the fields are not decoded, and no capture in the repo has either; the model has `Track.vca`/`Track.group` ready | `song.rs` (no VCA/group field) |
| "No Output" | the model has Stereo Out and buses only | reported per strip |
| Output/Master channels as strip destinations | only Bus destinations are decoded; the captures have no track playing into an Output channel | not measured |

## 6. The fixture

`SYNTHETIC_routing.logicx`, built by `make_synthetic_fixtures` from the MIT donor:

- track 0 (Inst 1): two sends, slot 0 → Bus 1 at 0 dB and slot 1 → Bus 3 at −6 dB, output Stereo;
- track 1 (Keys): output Bus 1;
- Aux 1 "Reverb": input Bus 1 (fed by track 0's send and track 1's output), output Bus 3, one
  Channel EQ;
- Aux 2 "Delay": input Bus 3, no arrange track (the importer must create it), no inserts;
- track 2 (GTR): a send to Bus 7 at 0 dB with no Aux on Bus 7 — a side-chain-only feed — and one
  Channel EQ.

The fixture proves the reader and importer shape. It does **not** prove that real Logic writes a
second send at slot 1 (only one send was ever captured) or that the slot table is optional; a
capture with two sends on one strip is owed.

## 7. Captures owed (only Traven can produce)

1. One strip with **two sends** to two buses, different levels (proves the second record/slot).
2. One **pre-fader** send (the eye on) on an otherwise identical strip (the `+0x40` byte).
3. One **VCA** moving two tracks (the VCA strip kind and the assignment field).
4. One **mix group** with two tracks (the group field and its attributes).
5. One **side-chain** compressor fed by a bus (where Logic stores the source, and whether it is a
   bus reference or a plug-in parameter).
