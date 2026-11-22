# Fix round 2 — Traven's report, sorted

From his voice note, 2026-11-21 18:40. I have separated what is unambiguous from what the
transcript garbled, so nothing gets built on a guess. **P0 blocks work; P1 is next; P2 is polish.**
Ticket ids continue: **H** (this round), with sub-items H1…H12.

## P0 — recording from the microphone is not picking up input again

**CORRECTION (Traven, 2026-11-22): the compressor's meter read −8.5 dB (not −88.5 dB) with no
audio. It must read exactly 0.00 dB at rest — and 0 dB with audio playing while no compression is
happening. "Obviously a compressor should be at zero dB unless you're doing compression."**

**H1.** This is a regression: recording worked after the timestamp-lag fix, and now the mic is not
being captured. Reproduce first, then fix; do not change anything else in the same commit.
**Known so far:** Traven was using a **mono input** ("for the mic i was using mono input"). Reproduce
on the mono path first — `InputSource::Mono(0)`, the strip's input ring on Mono, a mono-capable
device — and A/B it against stereo, which is the fastest way to tell whether the break is in the mono
capture path (capture → disk → arm) or in the device/arm path.
**Update (Traven, 2026-11-21 19:15): "daw is seeing the mic input but nothing is recording."** So the
device is opened and input is present, and the failure is now in the **record path**, not the device
path. With "no monitoring heard" from a minute earlier, the two together mean: **signal arrives, but
it neither reaches the monitor output nor gets written.** That is one broken junction, not two bugs —
most likely the capture feed and the monitor/record path diverging after the input-format ring was
added.

Check, in this order, with evidence:
0. **ANSWERED (Traven, 19:20): the strip meter DOES move.** Audio is in the engine. So the fault is
   at the monitor/record split, not in the device or the capture path: the same signal that lights
   the meter is not being summed into the track's output (monitoring) and not being handed to the
   recorder. Find the point where the engine's input is consumed for metering but not for those two.
1. Does the strip's **meter** move while he speaks? (If yes: audio is in the engine → the break is
   monitoring + recording only. If no: the tap is before the monitor split.)
2. Is the track **record-armed**, is the transport's **record** engaged, is **count-in** on (which
   delays the file), and does the recorder report "active" (a status/counter, not a guess)?
3. On stop, is a region created with a length of zero, or is no region created at all? That
   distinguishes "recorder never started" from "file written empty".
4. The **mono path**: `InputSource::Mono(0)` → `disk.rs` dual-mono write. A/B against stereo.
5. Because the meter moves, the most likely single junction is the **input feed**: `SetInput(Some(feed))`
   is consumed by the meter tap but the same frames must also (a) reach the strip's monitor sum and
   (b) reach the recorder. Check whether the feed is **cloned/split** correctly, and whether the
   format ring's change replaced the consumer side. Instrument both consumers with a counter and
   report the two numbers.

**Earlier clue (Traven, 2026-11-21 19:00): he does NOT hear input monitoring.** So this is not a
"recorded but empty file" bug — **no audio is reaching the monitor path at all**. That moves the
suspect list, in order:

1. **The device is not actually opened for that input** (wrong device, or `InputSource::Mono(0)` on an
   interface whose input 1 is not the mic, or the input ring says Mono while the device is stereo-only
   in the way it was opened).
2. **The monitor feed is not being sent** — `SetInput(Some(feed))` and the monitor gate on the strip
   (`monitor` flag, record-arm state, or the track's input being re-armed by the format ring).
3. **The capture ring is live but the engine is not consuming it** (device callback running at a
   different rate, or the feed silently dropped on device change).

Reproduction order: confirm the device is being opened at all (log/status line), then that frames
arrive in the capture callback (a counter), then that the monitor path is unmuted and the strip's
monitor flag is on. Do not touch the file-writing path until audio is audible in monitoring — if he
cannot hear it, nothing is arriving, and writing a file is a second problem.

Still asked of Traven: which device/interface, and whether any other app (or Logic) sees that input.

## P1 — unambiguous, build now

**H2. Loop and cycle selection is hard; add arrows and simplify it.** Selecting/looping in the
tracks area needs: left/right arrow buttons (and keys) that walk the cycle region by bar, a
one-drag way to set a loop, and a visible highlight that is easier to see. Acceptance: setting a
loop takes one drag or two arrow presses; the loop region is clearly visible at 1024 px; keyboard
cycle-left/right works.

**H3. Typing a BPM must clear the old value.** Today the existing tempo stays visible while typing,
so you type into "120.00". On focus the field should select all (so typing replaces), and Escape
restores. Same for any other numeric field that behaves this way — audit them all.

**H4. Oversampling is a selector, not a knob.** Every stock plug-in that supports oversampling gets
**Off / 2× / 4× / 8× / 16×** as a segmented control or dropdown in one obvious place (the bottom
bar), and the parameter knob disappears. 8× and 16× have to be real: the existing half-band
cascade scales by adding stages, with latency reported so PDC compensates.

**H5. Tape Delay needs tempo sync.** Straight/synced with note divisions (1/1 … 1/32, dotted and
triplet), following project tempo and tempo changes.

**H6. Delay feedback visualisation.** The delay display must show the taps/feedback moving across
the stereo field — nodes at their pan positions with animated echoes (the FabFilter-style picture he
described), not a static curve. This is the design-system display for the delay family.

**H7. Compressor display: only the red lines go.** Traven's clarification (2026-11-21): *"I'm not
saying for the comp that everything needs to go away — it's just the bunch of red lines that appear
when you're doing the gain reduction. Everything else looks fine, it's just some things need to be
slightly simple."*

So **do not redesign the compressor**. Keep the transfer curve, the knee, the IN/GR/OUT block and
the controls exactly as they are. The one change: while gain reduction is happening the display
draws a **bunch of red lines**; replace that with a single, quiet indication — one GR line or one
filled area following the reduction — so the compression reads at a glance instead of looking like a
fault. Everything else stays, only simplified where it is noisy.

**H8. Compressor range cap.** Cap the amount of compression on the face (not the DSP) at **30 dB**,
defaulting to a sensible 25 dB, so the control can be read at a glance.

**H9. Meter ballistics are too fast.** Gain-reduction meters (plug-in and strip) must move slowly
enough to read: attack fast enough to catch a transient, release deliberately slow, with the peak
held briefly. State the ballistics (attack/release/hold) in the report and test them.

## P2 — layout and controls

**H10. The three meter boxes do not line up.** In the plug-in/strip meter area the boxes must align,
and **GR belongs on or beside the GR needle**, not in a separate box. Redraw the meter block as one
aligned group.

**H11. Filter type as a dropdown.** The Filter plug-in's type (LP/HP/BP and any others) is a knob
today; make it a dropdown like the other type selectors.

**H12. Interactive effect result on the display.** (Interpretation, confirm before building: he
wants the display to show what the effect is doing *to the sound* — a result curve/waveform that
reacts — rather than a static diagram.) If that is right, it belongs to the same display work as H6
and H7.

## Garbled in the transcript — do not build until confirmed

These came through unclear; I am asking rather than guessing:
- "switch over to the end version of the play"
- "the amate / I think that is clean"
- "fab filter da bacterial tones and all they plug into it"
- "Project4, but just this to the correct team"
- "the effect result would be recorded"

## Sequencing

**H1 and H3 first** (both are quick and one of them blocks all recording work), then H4/H5 (delay
and oversampling are one engine pass), then H2 (loop), then H7/H8/H9/H10 (compressor + meters),
then H6/H12 (display animation), then H11.

Ticket **D** (GUI audit) and **H** overlap: H10/H11 are audit findings, so fold them into D's
findings document and fix them there if D starts first.

### H1 code-level lead (PMO, 2026-11-21 19:30)

Reading the monitor path rather than guessing:

```rust
// engine_sync.rs:161
fn monitors_of(p: &Project) -> Vec<MonitorTrack> {
    p.tracks.iter().enumerate()
        .filter(|(_, t)| t.kind == TrackKind::Audio && t.monitor)   // <-- both conditions
        .take(MAX_MONITORS)
```

Two things follow, and both are cheap to rule out:

1. **The track must be `TrackKind::Audio`.** An instrument, drummer or external-MIDI track with the
   **I** button lit produces **no monitor at all**, silently — no warning, nothing to see. If Traven
   recorded onto such a track, "I pressed I" is true and monitoring is still impossible by design.
   The engine should at least refuse the arm with a message rather than quietly do nothing.
2. **The strip meter and the monitor are different taps.** The meter can move while the monitor list
   is empty, which is exactly the reported pair of symptoms. Confirm where the input meter is fed
   from: if it reads the capture feed directly, a moving meter proves nothing about the monitor path
   — and that is precisely what we are seeing.

Then `hear_input` (`core.rs:1544`) adds the feed per monitor into `in_l/in_r`, and the recorder is a
third consumer. So the three-consumer model in this ticket stands: meter tap, monitor sum, recorder
hand-off — and the monitor list being **empty** would explain both "no monitoring" and "nothing
recorded" if the arm path also keys off the same track.

**Asked of Traven:** is the track he is recording onto an **audio** track (not an instrument or
drummer), and does the **I** button stay lit after he arms it?

### H1 second code-level lead (PMO, 2026-11-21 19:38) — the feed is taken ONCE

`capture.rs:658` and its use in `audio_rec.rs:227`:

```rust
/// The live input for [`crate::Command::SetInput`], once.
pub fn take_monitor_feed(&mut self) -> Option<Box<InputFeed>> { self.monitor.take() }

pub fn take_feed(&mut self) -> Option<Box<InputFeed>> {
    self.capture.as_mut()?.take_monitor_feed()      // Option: second call returns None
}
```

and in `audio_rec.rs` around line 231:

> "The output engine was replaced: the open input's monitoring feed went to the old one, so the
> input is opened again and its feed goes to the new engine. **Nothing is done while a take is
> being recorded.**"

So the live feed is a **single-owner** resource with three possible consumers — the meter tap, the
engine's monitor path (`Command::SetInput`), and the take. A second `take_feed()` silently returns
`None`. That is exactly the shape of the reported bug:

- **Monitoring but no recording**: the engine got the feed, the take never did.
- **Recording but no monitoring**: the take got the feed, the engine never did.
- **Neither, with a live meter**: the meter reads the capture directly and *neither* consumer got the
  feed.

Verify, in this order: (1) who calls `take_feed()` and how often per arm/record/open cycle;
(2) does the call happen while a take is being recorded (the comment says nothing is done then);
(3) after a device change or engine replacement, is the feed handed to the **new** engine; (4) does
the meter read the capture directly (if so, a moving meter is not evidence the engine has the feed).

Fix shape, if this is it: give the monitor and the take **separate feeds** (the feed is a ring of
samples, not a token), or hand the engine a clone-on-publish subscription rather than single
ownership, so monitoring and recording cannot starve each other.


---

## H1 — cause found and fixed (2026-11-21 19:45), on branch `delivery/main`

**The bug:** the capture produces exactly **one** monitoring feed — `take_monitor_feed()` clears it
— and `main` handed that feed to `Engine::send`, which consumes the command even when its queue is
full and only returns `false`. So the one feed was dropped, permanently: the input stayed open (the
meter kept moving, because peaks are counted in the capture callback), while the engine's monitor
sum and the take both had nothing. That is exactly "meter moves, no monitoring, nothing recorded".

**The fix (in the delivery tree, awaiting their review and merge):**
- `Engine::send_input(feed)` gives the feed **back** instead of dropping it (`PushError::Full`
  carries the command, so `Command::SetInput` is recovered).
- `AudioRecorder::pending_feed` keeps it until the next frame can deliver it; `forget_input` clears
  it so a device change starts clean.
- Regression test `a_feed_the_engine_refused_is_kept_for_the_next_frame`.
- Diagnostics kept from the failed agent: `Capture::frames_pushed`, `AudioRecorder::feeds_handed`
  and `input_line(monitors)` — device, rate, frames, monitors, feeds, levels — so the status line can
  say **"no frames from the device"** rather than leaving this to be guessed at. Delivery wires the
  status line.
- An ignored hardware test walks the real app path (input + output + monitor) for a manual run.

**Verified:** 770 app tests green in the delivery tree; the fix is committed to `delivery/main`
(`Mic: never drop the live input feed…`), not to `pro-wave` — delivery reviews and merges.

**Still unproven on hardware**: whether this was *the* cause on Traven's machine or one of two.
The `input_line` diagnostic answers that in one look: frames > 0 with monitors ≥ 1 means the feed is
now reaching the engine.

---

## Status 2026-11-22 00:55 (build 38, `6346894`)

| Item | State |
|---|---|
| H1 mic | fix + "no frames from the device" diagnostic shipped; **not confirmed on Traven's hardware** — he still sees problems, parked by him for now |
| H3 BPM field | ✅ shipped |
| H4 oversampling selector Off/2/4/8/16× | ✅ shipped (alias floor −8.7/−19.6/−31.1/−37.7 dB) |
| H5 Tape Delay sync | ✅ shipped (1/4 @120 = 500.0 ms exact) |
| H2 loop arrows, H11 Filter dropdown, ticket D GUI audit | team `gui` (worktree pw-gui) |
| H6 delay animation, chorus/phaser motion, H12 | team `motion` (pw-motion) |
| −88.5 dB GR bug, H7 red lines, H8 30 dB cap, H9 ballistics, H10 meter alignment, Pro-C gap list | team `dynamics` (pw-dynamics) |
| One EQ (Multi-Band EQ retired), Pro-Q feel, simple dynamic bands | team `eq` (pw-eq) |
| Black-box measurement of Pro-Q 4 / Pro-C 2 / Timeless 3 | team `research` (pw-research) |

Each team has its own worktree and branch (`team/*`), all on Claude Opus 5.5; the PMO integrates into
`delivery/main` → `pro-wave`. Disk is at 99% (11 GB free), so all teams share one build cache.
