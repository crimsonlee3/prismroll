# Pro Wave Classic — the OG palette, and the pre-design look measured against it

Traven: "add the OG theme back as an option". This is the evidence for the fourth palette,
**Pro Wave Classic**, next to Dark / Light / Black in the same persisted appearance setting.

The palette is a setting like the other three: Settings > General adds a fourth **Theme** button
(see `classic-settings-1280x800.png`), the choice is saved in `<config>/prowave/appearance.txt`
(`palette = classic`), and picking it calls `palette::set`, which bumps the generation the chrome
reads each frame — so the window redraws in it at once. The plug-in windows follow it the same
way `palette::set` already drove them: Classic is a dark look, so they take the plug-in family's
Dark theme (`PaletteId::plugin_theme`, tested).

The palette puts the old app's **colours** on the design system's **structure**: the old flat
greys, the old deep green/blue regions, the old blue plug-in slots are back, but the layout,
metrics, radii, gradients and the coloured-strip machinery are the design round's. The layout is
not rewound — the old look's structure is gone and stays gone.

## Where the old colours come from (git, not memory)

`git log --oneline -- crates/prowave-app/src/theme.rs` ends at `2d236fd` *"E9: Dark/Light/Black
palettes and the coloured mixer as a real, saved setting"*. The commit **before** the palette
work is its parent, **`e7c9338`**. Every number below was read there, from the file and line
named:

| Classic token | Hex | Old constant and source at `2d236fd^` (`e7c9338`) | Role |
|---|---|---|---|
| `app` | `#333333` | `mixer.rs:40` `MIXER_BG` | mixer backdrop (the token's one user) |
| `bar` | `#474747` | `transport.rs:18` `BAR_BG`; `main.rs:1587` menu row `from_gray(0x47)` | control bar and menu row |
| `panel` | `#3a3a3c` | `theme.rs:4` `BG` (egui `panel_fill`) | window/panel fill |
| `raise_` | `#3e3e3e` | `mixer.rs:41` `STRIP_BG` | raised surfaces, strip bodies |
| `ctrl` | `#5a5a5c` | `theme.rs:16` inactive/weak widget fill | generic controls |
| `ctrl_hi` | `#6a6a6c` | `theme.rs:19` hovered weak fill | hovered controls |
| `well` | `#2b2b2b` | `theme.rs:6` `GRID_BG` | text fields, wells |
| `hair` | `#222222` | `theme.rs:22` widget `bg_stroke` | widget outlines |
| `hair2` | `#3a3a3a` | `transport.rs:20` `SEG_BORDER` | frame/border grey |
| `text` | `#dcdcdc` | `theme.rs:7` `TEXT`; `widgets.rs:8` `TEXT` | body text |
| `label` | `#969696` | `widgets.rs:9` `TEXT_DIM` | secondary label |
| `dim` | `#7a7a7a` | `transport.rs:24` `ICON_DIM` | dim ink |
| `accent` | `#2f6fd8` | `theme.rs:8` `ACCENT_BLUE`; `widgets.rs:11` `BLUE` | accent |
| `accent_text` | `#dcdcdc` | old pressed buttons drew `TEXT` on the accent | text on accent |
| `sel` | `rgba(255,255,255,20)` | compromise, see below (`HEADER_SEL #585858`, `LANE_SEL #303030`, `SEL_BG #5a5a5a`) | selection |
| `hover` | `rgba(255,255,255,10)` | `library.rs:355` hover `from_white_alpha(10)` | hover wash |
| `lane` | `#2a2a2a` | `tracks_area.rs:32` `LANE_BG` | lane background |
| `lane_alt` | `#2a2a2a` | the old lanes did not alternate | alternating lanes |
| `lcd_top` | `#1c1c1e` | `transport.rs:25` `LCD_BG`, one flat colour at both gradient ends | transport read-out |
| `lcd_bottom` | `#1c1c1e` | as above | as above |
| `region_a` | `0.855` | `tracks_area.rs:1947` `region_fill` (`#4e·b0·4a`→`#2b9635` etc.) | region body |
| `region_h` | `0.855` | old name bar = body (`draw_region`, no separate strip) | region header |
| `region_txt` | `#e8eae9` | `draw_region`: `body.lerp_to_gamma(WHITE, 0.85)`, mean of the four old names | region name |
| `slot` | `#366fd2` | `mixer.rs:45` `PLUGIN_BLUE` | plug-in slot fill |
| `slot_bd` | `#555555` | `mixer.rs:44` `SLOT_GRAY` | slot ring/label grey |
| `slot_e` | `#2c2c2c` | `mixer.rs:43` `SLOT_EMPTY` | empty slot |
| `read_text` | `#6cd05a` | `mixer.rs:53` `READ_GREEN` | automation Read |
| `monitor_text` | `#e88a2c` | `tracks_area.rs:41` `MON_ON` | input monitoring |
| `shadow` | transparent | the old chrome was flat (no lit top edge) | top-edge highlight |

Where the old app had more greys than the design's tokens, one token takes the old constant that
dominates it; the others are the structure's. The fixed colours (Mute/Solo/Arm/Play/Cycle and
Aux/Out/Master/VCA, the meters) stay the design system's in every palette.

### One token, two old greys

The old selection was **two solid greys** — selected header row `#585858` and selected lane
`#303030` — while the new structure paints both from one `sel` colour over their own
background. A 20/255 white wash lands at `#49` on the header (old `#58`) and `#3a` on the lane
(old `#30`): the middle of the two, as close as one token gets. No value is both.

## How the pictures were taken

| File | Build | Command |
|---|---|---|
| `before-main-1280x800.png`, `before-mixer-1280x800.png` | `e7c9338` (`2d236fd^`, the pre-design look) | `prowave --layout-shots <dir>` and `PROWAVE_SHOT_SCENE=mix prowave --layout-shots <dir>`; the 1280 × 800 picture |
| `classic-main-1280x800.png`, `classic-mixer-1280x800.png` | this branch (`delivery/main` + Classic) | `PROWAVE_PALETTE=classic PROWAVE_SHOT_SIZE=1280x800 [PROWAVE_SHOT_SCENE=mix] prowave --layout-shots <dir>` |
| `classic-settings-1280x800.png` | this branch | the same, with `PROWAVE_SHOT_SCENE=settings-general`: Settings > General shows the fourth Theme button, **Pro Wave Classic**, selected |

Both windows are 1280 × 800 points (the pre-design build at 1.9 px/pt, the new build at 2.0
px/pt, so the PNGs differ in pixels; every measurement below is a mean over an element, not a
per-pixel diff). The pictures were inspected, not just measured.

## Measured: Classic vs the pre-design look, region by region (mean RGB, 0–255)

Flat element fills, mean RGB of the element's area:

| Region | Pre-design | Classic | Δ (R,G,B) |
|---|---|---|---|
| control bar | (71.0, 71.0, 71.0) | (71.0, 71.0, 71.0) | +0, +0, +0 |
| LCD read-out | (28.0, 28.0, 30.0) | (28.0, 28.0, 30.0) | +0, +0, +0 |
| tracks toolbar | (60.0, 60.0, 60.0) | (71.0, 71.0, 71.0) | +11, +11, +11 |
| tracks ruler | (56.0, 56.0, 56.0) | (58.0, 58.0, 60.0) | +2, +2, +4 |
| track header, unselected | (65.0, 65.0, 65.0) | (58.0, 58.0, 60.0) | −7, −7, −5 |
| track header, selected | (88.0, 88.0, 88.0) | (73.0, 73.0, 73.0) | −15, −15, −15 |
| lane, unselected | (43.0, 43.0, 43.0) | (41.2, 41.2, 41.2) | −1.8, −1.8, −1.8 |
| lane, selected | (46.6, 46.6, 46.6) | (58.0, 58.0, 60.0) | +11.4, +11.4, +13.4 |
| inspector panel | (58.0, 58.0, 58.0) | (58.0, 58.0, 60.0) | +0, +0, +2 |
| library panel | (56.0, 56.0, 56.0) | (58.0, 58.0, 60.0) | +2, +2, +4 |
| mixer backdrop | (51.0, 51.0, 51.0) | (51.0, 51.0, 51.0) | +0, +0, +0 |
| mixer toolbar | (60.0, 60.0, 60.0) | (71.0, 71.0, 71.0) | +11, +11, +11 |
| mixer strip body | (62.9, 62.9, 62.9) | (62.0, 62.0, 62.0) | −0.9, −0.9, −0.9 |
| plug-in slot (blue) | (54.0, 111.0, 210.0) | (54.0, 111.0, 210.0) | +0, +0, +0 |
| empty effect slot | (43.0, 43.0, 43.0) | (44.4, 44.4, 44.7) | +1.4, +1.4, +1.7 |
| fader groove | (36.0, 36.0, 36.0) | (42.0, 42.0, 42.0) | +6, +6, +6 |
| slot ring grey | (85.0, 85.0, 85.0) | (90.0, 90.0, 92.0) | +5, +5, +7 |

Region bodies, mean over the whole region band (body + header strip + note ink, so the flat
fill is inside these numbers):

| Region | Pre-design | Classic | Δ (R,G,B) |
|---|---|---|---|
| green region, whole band | (48.4, 152.6, 58.0) | (79.6, 161.2, 75.6) | +31.2, +8.6, +17.6 |
| green region, flat body fill | (43.0, 150.0, 53.0) | (73.0, 156.0, 69.0) | +30, +6, +16 |

Whole window:

| Window | Pre-design | Classic | Δ (R,G,B) |
|---|---|---|---|
| main window | (60.8, 69.6, 65.6) | (64.3, 71.2, 67.1) | +3.5, +1.7, +1.5 |
| mixer window | (61.6, 71.2, 67.3) | (65.2, 72.8, 68.8) | +3.6, +1.6, +1.5 |

**Summary:** 17 measured element regions, mean |Δ| **4.66 / 255** per channel; eight of the 17
are within 2/255 and four are exact (control bar, LCD, mixer backdrop, plug-in slot). The
residuals are the old greys the design merged into one token, listed above.

The region body is the one place the new structure cannot reproduce the old colour exactly: the
old `region_fill` **multiplied** the track colour (`0.72 · track`, saturation lifted 10 %) and
painted it opaque; the new structure paints the track colour at a **share over the lane**. No
share can desaturate, so `0.855` (least-squares across the four measured Logic colours) is the
closest the new structure gets: the green body comes out `#499c45` against the old `#2b9635`
(+30 red, the channel the old multiplier crushed). That is the "old colours on the new
structure" trade — the numbers say where the structure wins.

`rgb_compare.py` in this folder reproduces the table from the four PNGs
(`python3 rgb_compare.py`).
