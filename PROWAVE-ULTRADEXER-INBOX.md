# Ultra Dexer → ProWave: plug-in load inbox (protocol 1)

Ultra Dexer is a separate macOS app: a picture-card plug-in browser that loads a plug-in into the
DAW with one click. ProWave draws its whole UI with egui, so Ultra Dexer cannot click or type into
it. Instead Ultra Dexer writes small JSON requests into a folder and ProWave picks them up.

**The Ultra Dexer side is already built and waiting for this.** It writes requests and waits up to
4 s for an answer. If no answer comes, it deletes the request itself.

Owner: `prowave-app` (UI side). Nothing here touches the audio thread. All work happens in the UI
frame, through the same path as a click in the insert slot's plug-in menu
(`mixer.rs`: `pick_insert` + `apply_insert(.., InsertAct::Add(..))`).

## 1. Folder

```
~/Library/Application Support/ProWave/remote/
    hello.json          ProWave writes this. Presence and heartbeat.
    inbox/              Ultra Dexer writes requests here.
    outbox/             ProWave writes one answer per request here.
```

On startup, ProWave creates all three (`create_dir_all`). Then:

- **Heartbeat:** about every 2 s, rewrite `hello.json`, or just touch it so its modification time
  updates. Ultra Dexer counts ProWave as listening when the file is less than 10 s old.

  ```json
  { "app": "ProWave", "protocol": 1, "pid": 12345, "version": "<CARGO_PKG_VERSION>" }
  ```
- **Startup cleanup:** delete anything in `inbox/` older than 10 s. A stale request must never
  load by surprise.

## 2. Polling

About every 250 ms, from the egui `ui()`/update loop (main.rs), list `inbox/*.json`:

- Skip names that start with `.`. Ultra Dexer writes `.<id>.tmp` first, then renames it, so a
  `.json` file is always complete.
- Sort by file name. The names begin with a Unix timestamp, so sorting by name processes them in
  the order they were sent. A chain arrives as several files, one at a time; keep that order.
- For each file: read it, **delete it**, handle it, then write the answer.
- Call `ctx.request_repaint_after(250ms)` while ProWave is idle, so polling continues with no input.

Polling uses only std (`read_dir`, `metadata`, `fs::read`, `fs::remove_file`, `fs::write`). There's
no new dependency and no socket.

## 3. Request

```json
{
  "protocol": 1,
  "id": "6F1C…-UUID",
  "action": "insert",
  "target": "selected",
  "plugin": {
    "name": "Pro-Q 4",
    "vendor": "FabFilter",
    "kind": "effect",
    "formats": {
      "VST3": "/Library/Audio/Plug-Ins/VST3/FabFilter Pro-Q 4.vst3",
      "AU":   "/Library/Audio/Plug-Ins/Components/FabFilter Pro-Q 4.component",
      "VST":  "/Library/Audio/Plug-Ins/VST/FabFilter Pro-Q 4.vst"
    },
    "au": { "type": "aufx", "subtype": "FQ4p", "manufacturer": "FabF" },
    "variant": "Pro-Q 4 (Mono)"
  },
  "options": { "mono_to_stereo": false },
  "sent_at": "2026-11-20T21:04:05Z"
}
```

Field notes:

- **`kind`:** `"effect"`, `"instrument"` or `"midi_fx"`.
- **`formats`:** maps a format to its bundle path. It may lack any format. Ultra Dexer doesn't index
  CLAP yet.
- **`au`:** optional. It contains the same four-character codes that ProWave's
  `PluginInfo.id` uses for Audio Units (`type:subtype:manufacturer`).
- **`target`:**
  - `"selected"`: the selected strip (`Project::selected_track`).
  - `"bus"`: the user asked for "load to bus". Use the selected Aux if ProWave has a notion of one;
    otherwise treat it as `"selected"`, and say so in the message.
- **`variant` and `options`:** optional. They may be ignored in protocol 1.
- **Unknown fields:** ignore them.

## 4. Matching to the hosted catalog

Use `crate::hosted_plugins::catalog()` (`Vec<PluginInfo>`). Take the first rule that matches:

1. **Path:** `info.path` equals `formats["VST3"]` (for `Format::Vst3`), or the request's CLAP path
   if one is ever sent.
2. **Audio Unit codes:** `info.format == Format::AudioUnit` and
   `info.id == "{au.type}:{au.subtype}:{au.manufacturer}"`.
3. **Name and vendor:** compare with `norm()` (lowercase, letters and digits only) on both sides.
   Prefer Clap, then Vst3, then AudioUnit.
4. **ProWave's own effects:** if `vendor` is `"ProWave"` or `"Apple"`, match `name` against
   `FxKind` names (as `plugin_picker::matches` does). That lets Ultra Dexer load Channel EQ and the
   other built-ins by name.

If the catalog is still scanning (`hosted_plugins::scan_status()` is `Scan::Running`) and nothing
matched, answer `ok:false` with "ProWave is still scanning plug-ins — try again in a moment".

## 5. What to do

**Effect:** add `Pick::Hosted(info)` (or `Pick::Effect(kind)`) to the selected strip:

- `let i = p.selected_track; let k = p.tracks[i].inserts.len();`
- `apply_insert(p, v, i, k, InsertAct::Add(pick_insert(pick)))`
- Respect `prowave_engine::MAX_INSERTS`. If the strip is full, answer `ok:false` with
  "Track N's inserts are full".
- Open the plug-in window as a click in the menu would (`v.fx_window = Some((i, k))`), if that's
  what the menu does.

**Instrument:** if the selected track is a software instrument track, replace its instrument.
Otherwise create a new software instrument track with this instrument, as the New Track dialog
does, and select it.

**MIDI FX:** add it to the selected instrument track's MIDI FX, if ProWave has hosted MIDI FX.
Otherwise answer `ok:false`.

**Undo:** the load must be one undo step, the same as a load from the menu.

`pick_insert` and `apply_insert` are private to `mixer.rs`. Expose one small `pub(crate)` function
there rather than duplicating them, for example:

```rust
pub(crate) fn insert_on_selected(p: &mut Project, v: &mut MixerView, pick: Pick) -> Result<(usize, usize), String>
```

## 6. Answer

Write `outbox/<id>.json`. To make the write atomic, write `.<id>.tmp` and rename it:

```json
{ "protocol": 1, "id": "6F1C…", "ok": true,  "message": "Loaded Pro-Q 4 on Track 3 (slot 2)" }
{ "protocol": 1, "id": "6F1C…", "ok": false, "message": "Pro-Q 4 isn't in ProWave's plug-in list — rescan in Plug-in Manager" }
```

Ultra Dexer shows `message` to the user exactly as written, so make it a plain sentence. Ultra
Dexer deletes the answer after reading it. ProWave should also delete answers older than 60 s.

## 7. Tests (ui_test::Harness / unit)

- A request file for a known catalog entry adds one insert to the selected track and writes
  `ok:true`.
- An unknown plug-in writes `ok:false` and changes nothing.
- A full strip writes `ok:false` and changes nothing.
- Requests are processed in file-name order. For a chain of three, the inserts end up in that order.
- `.tmp` files are ignored. Requests older than 10 s at startup are deleted, not loaded.
- Matching rules 1–4 each pick the expected `PluginInfo`.

Run `cargo xtask check` as AGENTS.md requires.

## 8. Testing it by hand (no Ultra Dexer needed)

```bash
mkdir -p ~/Library/Application\ Support/ProWave/remote/inbox
cat > /tmp/r.json <<'J'
{"protocol":1,"id":"test-1","action":"insert","target":"selected",
 "plugin":{"name":"Channel EQ","vendor":"ProWave","kind":"effect","formats":{}}}
J
mv /tmp/r.json ~/Library/Application\ Support/ProWave/remote/inbox/$(date +%s)-test-1.json
sleep 1; cat ~/Library/Application\ Support/ProWave/remote/outbox/test-1.json
```
