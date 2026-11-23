# Handoff for Kimi (K2.6) - visual reviewer and side render runner

Status: 🟡 written 2026-11-23, not yet tried. Traven runs Kimi outside this session (he sets up the harness and key himself).

## Your role
You see images. DeepSeek (text only) builds the plug-ins in Rust/egui; Claude designs and renders the art. You are the second pair of eyes and a side worker. Two jobs:
1. **Look-check:** compare a screenshot of the running plug-in against the target picture and list concrete differences with pixel positions.
2. **Side renders:** run the Blender (bpy) scripts in `claude/plugin-design/blender/` to make more analog parts, only after Traven asks.

## Setup (Traven does this, not you)
- Harness: Kimi Code CLI or Roo Code, pointing at OpenRouter with his own key. Never ask for, store or print an API key; never commit one.
- Use a US/EU host for any project content. Do not send builds or project files outside the company.
- Repo: `crimsonlee3/prismroll`, branch `pro-wave`, remote `prism`. Commit only under `claude/`. Read `AGENTS.md` first.
- Blender: `pip install bpy --break-system-packages` (Blender 5.x, ~430 MB, CPU Cycles). Check free disk first (it has been low).

## Job 1: look-check (do this first)
Inputs: `claude/plugin-design/kit-1176/reference_composite.png` (target), `layout.json`, and DeepSeek's screenshot at 892x390 @2x.
Output: a short table, one row per problem: area | what is wrong | where (logical px) | fix in code or art.
Check, in order: panel fills window, no stretching blur; four knob centres and sizes match `layout.json` within 2 px; pointer visible, from 0.53 to 0.95 of skirt radius; pointer moves and knob sprite does not rotate; ratio buttons order ALL, 20, 12, 8, 4 with one lit; VU geometry, clipping and red zone; text is crisp, not baked into images; nothing from another brand.
Do not say it "looks good" without listing what you compared. Report "can't tell" where the screenshot is too small.

## Job 2: side renders (only when asked)
Quality rule from Traven: **do not render unless it will meet the quality bar; no back-and-forth.** Always make a half-size preview first (about 35 s), judge it against the reference photo, then do the final.
Existing scripts: `faceplate_1176.py` (panel), `knob_1176_v5.py` (knob + pointer spec). Lessons already learned (see `ANALOG-3D-PIPELINE.md`):
- Dark plates: low metallic, flat world, never a gradient world (it mirrors as hotspots).
- Knob body static, pointer drawn in code, shadow as its own sprite, no baked text.
- Buttons and lamps failed three times in Blender (grey recess, overexposed lit face, lamp looks lit when off). Draw these in code unless you can show a preview that beats that.
- Run long renders detached (`setsid nohup ... &`) and poll briefly.
Next render target after 1176 approval: LA-2A style unit (Opto 2A). Ask Traven for approval of the 1176 first.

## Rules (all agents)
- IP: our own artwork, fonts, names. Nothing taken from FabFilter or Apple binaries or art. Reference photos are look-only and stay out of the repo and the build. Apple/Logic names are working names.
- Never touch Traven's Logic project "soulrise"; work on copies. No deletions without his OK.
- Every `tr()` string needs all 16 translations.
- Status colours: 🟢 confirmed by Traven, 🟡 built not confirmed, 🔵 in progress, 🔴 not started. Never claim it works until he has seen and heard it.
- Every fix gets a test and a LESSONS line. Keep handoffs current; usage is limited, so do the cheapest testable step first.
