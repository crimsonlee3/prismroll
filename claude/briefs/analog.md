# Team analog — build the faceplates that are already designed (deferred, not queued)

Traven, 2026-11-22: "I got the analog faceplates… Claude did the finish on those… don't worry about
analog faceplates." So there is **no design work**: the spec is in the repo.

- Board: `claude/plugin-design/round2/Analog-Faceplates.dc.html` (open it; the generator
  `round2/generators/gen4_analog.py` holds every number if the board is ambiguous) and the picture
  `round2/png/Analog-Faceplates.png`.
- Mapping to Logic's circuits and to our compressor/EQ types: `claude/ANALOG-LOGIC-CONVERSION.md`
  (Compressor and Vintage Tube EQ rows verified against Logic; Console/Graphic rows still provisional).
- Photos for reference only: `~/Downloads/handoff/reference-analog/` — never copied into the repo.
When the queue is clear, the work is: render each faceplate from the board's measurements inside our
plug-in window (the controls sit on the artwork the board specifies), keep the design-system chrome
around it, and map each circuit to the engine's existing compressor/EQ modes with the conversion table
as the contract. Nothing here is designed twice.
