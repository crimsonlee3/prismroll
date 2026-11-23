# Smart Tool — the hover zones, for Traven's approval

Traven: "I don't know what's going on with the smart tool. When I hover on the side and try to make the pattern
smaller it moves the whole pattern. The smart tool is kind of messed up — it should follow how Studio One
follows. Come up with the different hover points and list them out, I'll tell you what I approve."

Model: Studio One's Smart Tool (pointer behaves by where it is on the event), with Logic's trim semantics.

## The zones on a region (audio)

| # | Zone | Where exactly | Cursor | What dragging does | Notes |
|---|---|---|---|---|---|
| 1 | **Trim start** | Left edge, **16 px** wide (or 25 % of height, whichever is larger, max 24 px), **full height except the two corners** | `⇤↔` bracket | Moves the region's start; content stays anchored, so it shortens/lengthens from the left | Snaps to the grid unless Option. Never moves the region. |
| 2 | **Trim end** | Right edge, same size | `↔⇥` bracket | Moves the region's end | Same rules |
| 3 | **Fade in** | Top-left **corner square**, 16 px wide × 12–16 px tall (20–30 % of a short region's height) | fade-in triangle | Drag right = longer fade in, left = shorter | Only on **audio**; on MIDI/pattern this is zone 1 |
| 4 | **Fade out** | Top-right corner square | fade-out triangle | Drag left = longer fade out | Only on audio |
| 5 | **Fade curve** | On the fade curve itself, mid-way (a small diamond handle) | ↔ | Bends the curve (log/exp); Option-click resets to linear | Only when a fade exists |
| 6 | **Move** | The body, everything not in 1–5 | ✋ hand | Moves the region (and every selected region) | Snaps unless Option |
| 7 | **Gain** (Studio One) | A thin **12 px** band along the **top-centre** of the body, with a small knob at the centre | ↕ with dB label | Drag up/down = region gain in dB; double-click = 0 dB | Needs a region-gain field in the model (small engine work) |
| 8 | **Loop / repeat handle** (MIDI, pattern, audio) | **Top-right inner** corner, a small circle **inside** zone 4/2, only when the region can loop | ↻ | Drag right = repeats the region's content | Needs region looping in the model — **not built yet**, so this zone stays absent until it is |
| 9 | **Crossfade** | Where two regions **overlap** on the same track: the overlap band, full height | ✖ | Drag = moves the crossfade point between them | Studio One's nicest trick; needs overlap-aware editing |
| 10 | **Marquee** (Command tool) | Lower half of the body | ⬚ | Time selection across tracks | Already implemented |
| 11 | **Open editor** | Double-click anywhere in the body | (none) | Opens piano roll / audio editor / pattern editor | Already there |

**Priority when two zones overlap:** corners (3,4) beat edges (1,2); edges (1,2) beat gain (7); gain beats move (6). A zone is chosen by the **press position**, never by where the pointer happens to be once the drag starts — that is the bug you hit: the region moved because the zone was recomputed after the pointer had travelled inward.

## What changes for MIDI and pattern (step-sequencer) regions

Same list minus the audio-only zones: **no fades (3–5)**, so their top corners trim; **no gain (7)** unless we add region gain for MIDI too (Studio One has it); loop (8) and crossfade (9) apply when the model supports them.

## Sizes

- Minimum hit width: **16 px**, growing with track height (25 %, capped at 24 px) so tall tracks are easy to grab.
- Corner height: **12 px**, or 30 % of a short region, whichever is bigger.
- Nothing smaller than **8 px** anywhere — Studio One is generous and that is why it feels forgiving.

## Also fixed with this work

- The zone is latched on mouse-down and used for the whole gesture (the actual bug).
- Cursors per zone, and the handles drawn on hover (already partly there).
- Trim shows the new start/end **time or bars** in a bubble while dragging, so you can see it shortening.

## Ask

Approve, delete, or reorder 1–11 and I will build exactly that. Anything marked "needs model/engine work" becomes its own small ticket rather than a half-feature.


---

# Recommendation (PMO) after Traven's question: is 11 zones too many?

Yes — 11 is too many to learn. Traven: "the one thing we don't have is a slice tool… should we just get it
smaller, just what is 100% needed?"

## What other DAWs actually do

| DAW | Smart pointer does | Slice |
|---|---|---|
| **Studio One** | corners = fade, edges = trim, body = move, a volume line/knob across the event = gain | **Split** = a key or a dedicated tool, snapped to the grid |
| **Logic** | Pointer + separate tools (Scissors, Marquee, Fade) chosen from a menu; Command-click switches tool | **Scissors** tool, click = cut at the click, snapped |
| **Ableton** | single arrow does everything by zone (fades, resize); no tool menus at all | **Cmd+E** splits at the playhead/selection |
| **Reaper** | one arrow, everything by zone/modifier, fully configurable | **S** = split at cursor |
| **Pro Tools** | dedicated tools (trim, selector, grabber, smart tool combines them) | **B** = separate region at playhead |

The pattern: **everyone keeps the pointer's zones to about five** (trim, fade, move, gain, marquee) and puts
**slice on a modifier or a key**, not as a hover zone. A slice zone on the edge of a region is dangerous: it
sits next to trim, and a 2 px miss destroys a region instead of shortening it.

## The reduced Smart Tool — approve this instead of 11

**Five hover zones (what 100 % needs):**
1. **Trim start** — left edge band
2. **Trim end** — right edge band
3. **Fade in** — top-left corner (audio only)
4. **Fade out** — top-right corner (audio only)
5. **Move** — the body

**Modifiers, no extra zones:**
- **Slice**: hold **Alt** (or press **S** as a toggle, like Reaper/Ableton) → a vertical slice line follows the
  pointer, **snapped to the current Snap setting** (bar / beat / 1/16, whatever he has), and click cuts there.
  Option on the slice = no snap. Works on **audio regions** (real split + optional crossfade), **MIDI regions**
  (notes split at the snapped line, the region split too), and **pattern regions** (the step row splits at the
  snapped step). This is the slice tool he asked for, and it inherits the project's snap automatically.
- **Marquee**: Command-drag in the lower half (already working).
- **Open editor**: double-click (already working).

**Deferred, not deleted:** gain line, loop handle, crossfade zone. Each needs model work (region gain, region
looping, overlap editing) and each adds a zone to learn; they come back as their own tickets when the model
supports them.

**Why this is better:** five zones fit the "hover and it just works" promise; slice is discoverable (a visible
snapped line before you commit) and cannot be hit by accident while trimming; and it matches what every DAW he
has used does.


---

# APPROVED (Traven, 2026-11-22): seven zones, slice and gain included

"the slice tool and the gain tool need to be part of it because I do that a lot when mixing — I'm always
slicing and chopping audio and always messing with the gain. Fade in, fade out, move body — maybe yes,
seven to start right now."

## The seven, and where they sit (no ambiguity, no overlap)

| # | Zone | Geometry | Cursor | Behaviour |
|---|---|---|---|---|
| 1 | **Trim start** | left edge band, 16 px (25 % of height, cap 24) | bracket | Drag = shorten from the left, content anchored, snapped |
| 2 | **Trim end** | right edge band, same | bracket | Drag = shorten from the right |
| 3 | **Fade in** | **top-left corner** square 16 × max(12, 30 % of height) — audio only | fade triangle | Drag = fade-in length |
| 4 | **Fade out** | **top-right corner** square — audio only | fade triangle | Drag = fade-out length |
| 5 | **Gain** | **top band, centre** (everything in the top 30 % between the two fade corners), with a small knob at the middle and a thin line across the region | ↕ with dB bubble | Drag up/down = region gain; double-click = 0 dB. Needs a per-region gain field (small model + engine addition) |
| 6 | **Slice** | **bottom band, 25 % of height** | scissors | Hover shows a **snapped vertical slice line**; click cuts there. Snaps to the project Snap (bar/beat/1-16); Option-slice = no snap. Audio = real split (+ optional brief crossfade), MIDI = notes and region split, pattern = step row splits |
| 7 | **Move** | the middle body | ✋ | Move, with the whole selection |

**Priority:** corners (3,4) > edges (1,2) > gain (5) > slice (6) > move (7). The zone is **latched on
mouse-down** and holds for the gesture — that is the bug that made trimming feel like moving.

**Audio-only:** fades (3,4). **Everything:** trim, gain, slice, move. On MIDI/pattern regions the top corners
become trim, as Logic does.
