# Pro Wave — main-session handoff (2026-11-27, 22:45 Asia/Manila)

Written so a fresh session can **finish the queue tonight** without re-deriving anything.
Traven's instruction: *"make a perfect handoff for a new session to pick up from here and get this done
tonight."* He starts a new session when the queue is clear.

---

## 1. State, verified at handoff time

| Thing | Value |
|---|---|
| Phase worktree | `~/Documents/deepseek-harness/default-workspace/pw-logicimport2`, branch `team/logicimport2` |
| Phase head | **`56dc29c` "Version 0.5.0"** — working tree **clean** |
| Delivery | `pw-delivery` at **the same commit** (`delivery/main` fast-forwarded) |
| Suites at that head | app **1224 passed, 0 failed, 5 ignored** · engine **465 passed, 3 ignored** · project 15 |
| Shipped build | **`~/Downloads/ProWave-0.5.0-macOS-arm64.zip`** (unzipped + signature + `--version` verified) |
| Older builds kept | 0.4.3, 0.4.4, 0.4.5, 0.4.7, 0.4.8, 0.4.9 in the same folder (rollback), plus `ProWave-macOS-arm64-build45.zip` |
| `/Applications` | **empty on purpose** — he runs from Downloads; do not install without his word |
| Disk | 38 GB free |

**All seven stock units now run the models from his NullLab plug-ins** and every one verifies inside the
contract against his own binaries. That was the headline of tonight and it is done.

---

## 2. How to build and ship (copy these; they are the exact commands)

```sh
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_HOME=/Users/travenlee/Documents/deepseek-harness/default-workspace/.cargo-home
export CARGO_TARGET_DIR=/Users/travenlee/Documents/deepseek-harness/default-workspace/pw-logicimport2/target
export CARGO_INCREMENTAL=0

# 1. build from the delivery line (cargo rewrites Cargo.lock — always revert it first)
cd ~/Documents/deepseek-harness/default-workspace/pw-delivery
git checkout -- Cargo.lock 2>/dev/null
git merge --ff-only team/logicimport2
cargo build -p prowave-app --release --offline

# 2. bundle + zip into Downloads (ditto keeps the bundle intact; codesign after the bundle exists)
BIN=$CARGO_TARGET_DIR/release/prowave
ICNS=~/Documents/deepseek-harness/default-workspace/pw-delivery/dist/macos/prowave.icns
V=$("$BIN" --version | awk '{print $3}')
APP="$HOME/Downloads/Pro Wave $V.app"; ZIP="$HOME/Downloads/ProWave-$V-macOS-arm64.zip"
rm -rf "$APP" "$ZIP"; mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$ICNS" "$APP/Contents/Resources/prowave.icns"; cp "$BIN" "$APP/Contents/MacOS/prowave"
# Info.plist: CFBundleExecutable=prowave, CFBundleIdentifier=studio.prowave.app,
# CFBundleShortVersionString=CFBundleVersion=$V, LSMinimumSystemVersion=11.0,
# NSHighResolutionCapable=true, NSMicrophoneUsageDescription="Pro Wave records audio from your inputs."
# The entitlement lets the system's plug-in host instantiate third-party AUs; without it every
# one of them fails with -3000 and the inserts pass the sound through (see POST-0.5.1.md).
# Sign with the stable "Pro Wave Dev" self-signed identity when it is in the keychain: macOS
# keys a TCC grant (Downloads/Documents access for plug-ins) to the signing identity, so a new
# identity every build asks again. Ad-hoc (`-`) is the fallback on a machine without it.
SIGN="Pro Wave Dev"
security find-identity -v -p codesigning 2>/dev/null | grep -q "$SIGN" || SIGN="-"
codesign --force --deep --sign "$SIGN" --entitlements "$REPO/dist/macos/prowave.entitlements" "$APP"
ditto -c -k --keepParent "$APP" "$ZIP"; rm -rf "$APP"
# verify: unzip to a temp dir, run --version, codesign --verify --deep --strict
```

**Push recipe** (the phase file's `cat` recipe is wrong — run the script, never cat it):

```sh
cd ~/Documents/deepseek-harness/default-workspace/pw-logicimport2
AUTH=$("$HOME/.config/prismroll/auth-header")
git -c http.extraheader="$AUTH" push origin team/logicimport2
```

Repo: `https://github.com/crimsonlee3/prismroll` (private). Version lives in
`crates/prowave-app/Cargo.toml`; bump it for every build he is given, and commit the lockfile with it.

---

## 3. The measurement tooling (this is why the ports are trustworthy)

He built a standalone plug-in set (NullLab, 7 units × AU/VST3/CLAP) and said: *"get the new code added to
our stock plugins so they sound better. I will QC check them myself in the daw."* The method:

1. **`audio/stock/render_ref.py`** — hosts each installed NullLab **VST3** in `pedalboard`
   (`/Users/travenlee/Documents/deepseek-harness/default-workspace/audio/.venv/bin/python`) and renders
   reference signals + `measurements.json`. References are already in `audio/stock/analog-ref/<unit>/`.
   Unit folder names: `fet_76 opto_2a bus_comp classic_vca console_pre graphic_eq tube_eq`.
2. **`analog_ab --ref <folder-name>`** — renders the same signals through **our** unit and prints the diff
   with the contract as pass/fail. **The argument is the reference folder name, not the harness unit id**
   (`--ref fet_76`, never `--ref fet76`; passing the id prints "no reference setup").
   ```sh
   cargo run -q -p prowave-engine --offline --example analog_ab -- --ref fet_76
   ```
3. **`analog_ab --raw-in/--raw-out [--set IDX=VALUE]`** + **`audio/stock/compare_units.py`** — feeds
   byte-identical audio to his plug-in and ours and measures with one piece of code (the strict check;
   use it for anything where "same metrics" is not enough).

Contract (from `claude/ANALOG-LOGIC-CONVERSION.md`): clean models null ≤ −60 dB; saturating models gain
reduction within **0.5 dB** per step and harmonics within **3 dB** up to the 5th. **Bypassed must stay
byte-identical** — there is a golden test for it and it is the reason a "new sound" cannot change every
project that has the unit switched off.

---

## 4. What is DONE (do not redo)

Everything below is merged, tested and in 0.5.0:

- **The seven stock units** run his models: FET 76, Classic VCA, Bus VCA, Opto 2A, Console Pre (all in
  `prowave-engine/src/analog.rs`), Graphic EQ (`eq.rs`), Tube EQ (`pult_eq.rs`). Numbers:
  `docs/logic-import/ANALOG-PORT-STATE.md`.
- **Linear phase** on Channel/Multi-Band EQ and Graphic EQ (appended switch, 4096-tap FIR, 2048 samples
  reported to PDC, ~30 % of a core while on). `docs/logic-import/LINEAR-PHASE.md`.
- **Stem import screen** (`stem_import.rs`): roles from name+content, bulk rename, colours, order.
- **Intel-only marking for AUs** (in-process CoreFoundation read, 590 ms for 1,008 components, cached in
  `plugins.txt`; `plutil` measured at 4.86 s and rejected).
- **Crash safety**: per-plug-in **In-process** switch, sandboxed by **default** for AU/VST3/CLAP, crash
  named once on the status line, dead frame watchdog, recovery copy offered after an unclean exit.
- **Mixer**: 50 inserts, 200 buses (all menus scroll), Output opens a routing menu, Aux in/out editable
  with loops refused, Solo All / Mute All with restore, Cmd-click multi-strip drags (relative, clamped,
  one undo), Stereo Out mono fold, strip drag reorder, inline rename on every surface.
- **Plugs/UI**: dense product-grouped plug-in menus, right-hanging submenu, duplicate-format hiding,
  Intel-only rows, window opens on add *and* change *and* instrument pick, filled slot click opens the
  plug-in (Option/right-click = menu), project open opens no windows.
- **I/O trims** folded into one entry on the window's bottom bar (Q27/Q33/Q34), covering every stock unit
  that processes audio, appended after existing parameters so **no automation index moved**.
- **Import**: 44.1/48 k conversion question, auto-stretch question, "Don't ask again" + preference.
- **Browser**: resizable pane remembered across restarts; favourites; multi-file drag; lanes ≥ 360 pt.
- **TrueMIDI** in its own window (View ▸ Show TrueMIDI), accepts browser drops.
- **Engine**: leaked-sound bug fixed (a strip the project lost is now released), seek/wrap gap 149 →
  21 ms and **cycle wraps gapless** (prefetch primed at the wrap), refused plug-in tries once instead of
  ~104×/s.
- **Tests**: the two order-dependent tests are gone (five parallel runs + a serial run green).

---

## 5. What is NOT done (the list to finish tonight)

Ordered by value. Each says where to start and what "done" means.

1. **Export/mixdown confidence on the new DSP.** Nothing has been bounced through the *new* units. Check
   `bounce`/`offline render` still nulls and that the new latency reporting reaches PDC in a bounce.
   Accept: bounce a track with FET 76 + Tube EQ + linear-phase EQ, compare the first samples to the live
   path within one sample of the reported latency sum.
2. **Q17 — disable a plug-in so it leaves RAM** (`disable-unload`). Today Bypass keeps the instance.
   Add a real unload (drop the instance, keep the slot and its state), and a distinct visual state.
   Files: `hosted_plugins.rs`, `mixer.rs` (insert menu), `engine_sync`. Accept: after disable the
   process's plug-in count for that slot is zero and re-enable restores the sound byte-identically.
3. **Q18 — power switch on the Instrument slot.** Instrument off = its player released, notes silent,
   instrument editor refused, re-enable re-instantiates. `mixer.rs` + `engine_sync`.
4. **Q11 — lane height / zoom in the menus.** Tempo field behaviour landed; the lane-height commands did
   not. Add View menu zoom entries (in/out/reset) and remember them. `tracks_area.rs`, `menus.rs`.
5. **Q9 — track stacks: the summing options.** The stack code exists; Traven has never said whether he
   wants the summing-stack options (aux feeding, input for the stack) or simply folder stacks. **Ask him
   before building** — this is his product call, one question.
6. **Import Report line for an Intel-only AU.** AUs are marked now; add the line to `logic_project.rs`'s
   report when a project names one. Small, self-contained.
7. **Q30's last proof — a real crashing AU fixture.** Needs Apple's **AudioUnitSDK** vendored into
   `prowave-plugin-host`'s test tree (the installed SDK lacks `AudioComponentPlugInInterface`/`AUBase`).
   The CLAP fixture proves the *mechanism* only. Do not claim the AU proof with it.
8. **Stem read moves off the UI thread.** Detection runs synchronously today; a 20-file set blocks the
   window. Accept: the screen appears immediately and rows fill in.

## 6. Decisions waiting on Traven (ask, do not guess)

1. **Latency truth.** Our ports report their own true latency (42 samples at 48 k, 70 at 44.1 k) instead of
   his 61/5/6. PDC is correct and our projects stay in time, but an A/B against his AU is offset by
   19 samples. Matching his constants means his filter design (and touches the Compressor/Overdrive
   oversampler).
2. **Sample null on the Tube EQ** is −2.2 dB because his oversampler is a different all-pass phase; the
   spectral contract is met. A true null needs copying JUCE's filter (GPL) — the lead deliberately did not.
3. **Linear-phase cost**: 42.7 ms + 28–41 % of a core per instance *while enabled* (off by default).
   Shorter FIR halves both but breaks the 0.5 dB low-end contract.
4. **Missing controls**: his Classic VCA has an *attack*, his Console has *Auto Gain*; ours use his
   defaults because he froze the faceplates.
5. **Graphic EQ 4 kHz position**: ours has 7 high-frequency positions, his 6.

---

## 7. Traps that each cost time once

1. **`--ref` takes the reference folder name** (`fet_76`), not the harness unit id (`fet76`).
2. **The 16 locale files conflict on every merge** (both sides append). Resolve by keeping both sides and
   dropping duplicate keys; the i18n completeness gate is a hard gate and will tell you if you missed one.
   Script used, in `crates/prowave-app/locales`: strip conflict markers, dedupe on the key before `=`.
3. **`Cargo.lock` drifts** every build. Revert it before merging into `pw-delivery`, and commit it with
   any version bump.
4. **Never `cat` `~/.config/prismroll/auth-header`** — run it into a variable (`AUTH=$(...)`).
5. **`auval -a` takes minutes** (1,000+ AUs) and gets backgrounded; validate one unit instead:
   `auval -v aufx Ft76 Trvn`.
6. **`NullLabRender` (his offline host) calls `std::_Exit(0)`** after writing the WAV on purpose — a
   non-zero exit is not a failure. In our repo: `audio/tools/render_plugin/main.cpp:308`.
7. **`clap-juce-extensions` must stay pinned** to `3837f4a6ed2ab0ba46aba69ae5b7041c7c64ce74`
   (`audio/CMakeLists.txt:31`) — the released tag predates JUCE 8.
8. **`juce_dsp` is linked, not included** (`audio/CMakeLists.txt:69,130`); the include hack causes
   duplicate symbols.
9. **A stray `NullLab Gain`** (installed 19 Nov, not in his set/manifest/kit) was removed tonight. If it
   reappears, it is not part of the stock set — do not add it to the kit.
10. **The rclone sync to Google Drive is stuck** at 313 MB of ~1.1 GB after three days (shared client_id
    being retired). The zip in Downloads is the artifact; do not wait on Drive.
11. **He is testing from `~/Downloads/Pro Wave <ver>.app`**, not `/Applications`. Never launch or replace
    his running instance; kill only a process you positively started.
12. **Copies only** with his `.logicx` projects, never `soulrise`; delete the copy after; never save over
    an original.

---

## 8. Working discipline (this is what kept the build safe)

- **One commit per fix**, revertable singly; a test that fails before and passes after; no `#[ignore]`,
  no loosened assertions; full suite after each merge.
- **Nothing lands on `delivery/main` except by the integrating session** (fast-forward only), and **no
  install without Traven's word**.
- **A build is only shippable after the release profile compiles** — the test profile has caught nothing
  twice now (the `ScannedPlugin` return type was release-only). Always `cargo build --release` before
  packaging.
- **Push every branch you want to survive**; three leads died mid-order tonight and only the pushed work
  survived.
- **Team shape** he asked for: phase delivery lead → team leads → teams/subagents, QC → PMO, plus a
  special-projects section. Worktrees per lead (`pw-flex`, `pw-routeui`, `pw-workflow`, `pw-plugins`,
  `pw-stockmap`, `pw-arrangement`, `pw-gain`, `pw-tubeeq`, `pw-testorder`), branch `team/<name>`, push,
  report in the five-part shape (D/E/B/N/needs).

## 9. Where the written record lives

- `docs/logic-import/NEXT-QUEUE.md` — every ticket Q1–Q36 with his words and acceptance criteria.
- `docs/logic-import/ANALOG-PORT-STATE.md` — the ports: sources, numbers, rules, what changed per unit.
- `docs/logic-import/LINEAR-PHASE.md` — the FIR design, latency and CPU.
- `docs/logic-import/FLEX-FINDINGS.md`, `docs/PERF-TICKETS.md` — the performance measurements (145 s of
  his project: 2.95 % mean load, zero over-budget, zero gaps).
- `docs/logic-import/MORNING.md` — what 0.4.2/0.4.3 carried and how to test it.
- `~/Downloads/handoffs/STOCK-PLUGINS-handoff.md` — **his** handoff for the plug-in set (7 × 3 formats,
  identity table, build/verify/package, seven traps). Its claims were verified against the disk.
- `claude/LOGIC-IMPORT-PHASE.md`, `GOVERNANCE.md`, `DESIGN-HANDOFF-3.md`,
  `claude/ANALOG-LOGIC-CONVERSION.md` — the phase contract, governance, design, and the analog baseline
  contract.

## 10. Suggested first moves for the new session

1. `cd pw-logicimport2 && git log --oneline -1 && cargo test -p prowave-app -p prowave-engine --offline`
   — confirm 1224/465 green and clean.
2. Ask Traven the five decisions in §6 (one message, numbered) and start on §5 item 1 (bounce through the
   new units) while he answers — it is the only item that could invalidate tonight's work.
3. Then §5 items 2, 3, 4 (the three queue items he has been waiting for), each its own commit + build.
4. Package 0.5.1 into Downloads, verify by unzipping, and tell him what to listen for.
