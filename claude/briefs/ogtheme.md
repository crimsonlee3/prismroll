# Team ogtheme — bring back the original Pro Wave look as a fourth palette

Traven: "add the OG theme back as an option." The app had its own look before Claude's design pass:
flat Logic-grey chrome, the original region colours, the old accent. The design work replaced the
chrome but the old look must remain **selectable**, not lost.

What to do:
1. **Recover the original palette from git**, not from memory: `git log --oneline -- crates/prowave-app/src/theme.rs`
   and read the file at the commit **before** the palette work (`2d236fd` "E9: Dark/Light/Black palettes…").
   Collect its background, bar, panel, text, accent, selection, meter and warning values, plus the
   original region/track colours if they lived there.
2. **Add it as a fourth palette** — call it **"Pro Wave Classic"** (OG) — alongside Dark, Light and Black,
   in the same setting (persisted, applied without restart, plug-in windows follow it). Where the old
   look had a different *shape* (e.g. flatter panels, no tactile knob highlight), do not try to rewind the
   layout: this is the old **colours**, so the app looks the way it used to while keeping the new
   structure. Say that plainly in the report.
3. **Prove it matches**: render the main window, the mixer and a plug-in window in Classic and compare
   against the pre-design build's screenshots of the same screens (they exist in `claude/shots/` or take
   them from a checkout of the old commit: `git worktree add ../pw-og 6346894` is too new — use the commit
   before the design rounds, `git log --oneline | grep 'Design round 2'` and the one before it) — mean RGB
   per region and the sampled text colours should be within a couple of levels.
4. Settings lists four palettes; the i18n gate covers new strings; tests for the palette round-trip.
Check `claude/briefs/COMMON.md` for env/rules. Worktree: `../pw-ogtheme`, branch `team/ogtheme`.
