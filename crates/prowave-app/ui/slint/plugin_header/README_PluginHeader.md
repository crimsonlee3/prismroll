# Pro Wave — 1-Row Plugin Header Bar (`PluginHeaderBar.slint`)

Drop `PluginHeaderBar.slint` into your `slint/` folder alongside `prowave_theme.slint`.

## Modes
- `is_stock_analog: true` — Full 1-row 44 px header for Pro Wave stock & analog plugins:
  - Left: Power LED, Preset `< Default * v >`, `A | B` Compare, Undo/Redo, Copy/Paste
  - Center: `HP`, `LP`, `MIX`, `HARM`, `OUT` rotary micro-knobs with inline readouts
  - Right: `BYPASS`, `DELTA`, `AUTO` (Auto Gain), `SC`, `2x` Oversampling, `STEREO` mode, `100%` View Size, `Link`, `Pin`, `•••`
- `is_stock_analog: false` — Universal AU / VST3 wrapper bar (Power, Plugin Title, Preset `< >`, `A | B`, Undo/Redo, Copy/Paste, View Size, Link, Pin, `•••`).
