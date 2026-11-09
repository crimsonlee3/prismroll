# PrismRoll team board

Every Claude session working on PrismRoll (desktop, phone, cloud) reads this before starting and
updates it after each milestone. Claim work before touching files. One writer per area.

- Repo copy (source of truth for sessions on this Mac): `docs/TEAM-BOARD.md`
- Phone/claude.ai copy: private artifact "PrismRoll Team Board", https://claude.ai/artifact/MAky8oGYrcBK7gGEjnym9v (slug a3539032-870d-4ceb-ac29-39682b5caec5; rebuild `docs/board/index.html` from this file and republish)

Last updated: 2026-11-09 20:45, by the desktop Code session "Logic track loop" (branch below).

## Installed on the Mac (what the user's projects load)

| Component | Version | Notes |
|---|---|---|
| PrismRoll.component (AU) | 0.1.13 | Unchanged. Its exact source is not on this Mac. Do not reinstall or downgrade. |
| PrismRoll MIDI FX | 0.1.13 | Unchanged. |
| PrismRoll Logic Transfer.app (companion) | 0.1.16 (first build) | Installed by the user 2026-11-09. |

Backup of the working 0.1.13 setup: `~/Documents/PrismRoll Backups/0.1.13 installed (backup 2026-11-07)`.
The companion installer also keeps a copy in `/Library/Application Support/PrismRoll/Helper Backups`.

## Built, waiting for the user

- `~/Downloads/PrismRoll-Logic-Transfer-v0.1.16c-Hotfix.pkg` (sha256 `1b20c43b…a9ca4b`): companion only.
  Adds the Quick Sampler one-drag tile and the display fixes. Not installed yet.

## Code

- Repo: `~/Documents/PrismRoll-Source`, branch `claude/logic-track-loop-0.1.16`, head `d715fd4`. Not pushed.
- Do not push, publish, or install anything without the user's OK in that session.

## Claims (who owns what right now)

| Area | Owner | Status |
|---|---|---|
| `MacHelper/` companion: `LogicTrackLoop.swift`, `QuickSamplerTrackLoop.swift`, `TransferDragView.swift`, `AUInstrumentDragView.swift`, `main.swift`, `MacHelper/Resources/*.cst` | Desktop "Logic track loop" session | Done for 0.1.16c; free after the user's test |
| `docs/Logic-Track-Loop-0.1.16.md`, `docs/research/` | Desktop "Logic track loop" session | Up to date |
| Plug-in C++ (`Source/`) | Nobody | Free. Note: installed AU is 0.1.13 and its source is missing |
| Plugin index / sample folder browser | Desktop session "Plugin index with sample folder browser" | Separate scratch folder; does not touch this repo |

## Where we stopped

Done and verified live in Logic 11.0.1:
- AU channel: one drag creates a new track with the exact AU, its patch, and the MIDI (Serum 2, Scorch 2,
  Pandora, Ravel). Installed 0.1.16 companion tested end to end on 2026-11-09.
- Sample channel: one drag creates a Quick Sampler track with the sample, root key, Classic or One Shot
  mode, and the MIDI (test bundle; built 0.1.16c).

Next (in order):
1. User installs 0.1.16c and sends a real sample channel from PrismRoll (not yet tried).
2. Open items: Quick Sampler setting name shows "#default"; gain/pan/Cut Itself not mapped; MIDI with
   several tracks or tempo changes; Logic versions other than 11.0.1.

## Logic state (do not touch the user's projects)

- `soulrise` is the user's real project. Never close, save or edit it.
- `Untitled 13` is a throwaway test project (Serum 2, A4 Tone, A4 OneShot tracks). Close without saving.

## Rules

1. Read this board first. If an area is claimed, ask the user before working on it.
2. Claim the area (edit the table) before editing files; release it when done.
3. Update "Where we stopped" and versions after every milestone, in both copies.
4. Never overwrite, close or save the user's Logic projects; never reinstall the plug-in AU.
