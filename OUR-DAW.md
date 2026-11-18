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
