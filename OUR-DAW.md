# Our DAW (working name) — fork of ML Studio

Branch `our-daw` in `crimsonlee3/prismroll`, to move to its own repo later. Base: ML Studio (Michael Lane's edition of
Lemon Studio, GPL-3.0-or-later) from `Dorfhaus/ML-Studio`, branch `michael-lane` @ fc8717a (release 2026.11.18.1).
Plan: artifact "Peel Studio vs ML Studio — Feature Audit & Consolidation Plan" and the Team Board (🎛️ Team DAW).

## Changes from ML Studio
- Updates switched off (`crates/os-app/src/updates.rs`, `UPDATES_DISABLED`): the app never installs ML Studio builds.
- Mac build: `.github/workflows/our-daw-mac.yml` builds the Apple-silicon app on every push to `our-daw` and publishes
  `out/OurDAW-macOS-arm64.zip` on `builds/our-daw`.

## Licence
GPL-3.0-or-later like the upstream. Keep LICENSE, THIRD-PARTY-NOTICES.txt and upstream attribution.

## Speed work (unclunkify)

1. **Mac screen updates (build 2).** Upstream softbuffer on macOS made a whole-window buffer every frame, said it was
   blank (age 0) so the app copied the entire canvas, then wrapped it in a new CGImage the window server uploaded again:
   ~60 MB moved per frame. `vendor/softbuffer` (patched 0.4.8) keeps the canvas, reports age 1, and shows it from two
   IOSurfaces in turn, copying only the damaged rects (unified memory: no upload). Plugin GUIs were starved by this.
2. **Next: draw on the GPU.** Replace the tiny-skia CPU canvas with a Metal renderer (os-ui `Canvas` backend), keeping the
   CPU canvas for tests.
3. **Then: interface styles.** Logic / Studio One / FL / Pro Tools looks and a build-your-own layout, mix and match.
