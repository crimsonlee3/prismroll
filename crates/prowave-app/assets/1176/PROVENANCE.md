# 1176 kit artwork — provenance and licence

These files are the **1176 kit** for the FET 76 faceplate (`FxKind::Fet76`). They are
first-party artwork, made for Pro Wave by the project's own design pipeline — not vendor
artwork, not a copy of any commercial plug-in's graphics, and not traced from a photograph.

| File | What it is | Made by |
|---|---|---|
| `panel@2x.png` | Faceplate: brushed black anodised plate, rack ears, silver trim, screws. 1784×780 = 2× the 892×390 logical surface. No controls, no text baked in. | Blender script `claude/plugin-design/blender/faceplate_1176.py` (Cycles, CPU) |
| `knob_body@3x.png` | One knob body: black knurled skirt, brushed aluminium cap. 640×640, skirt 612 px centred. No pointer baked in, rendered unlit-directionally so it can be drawn unrotated. | Blender script `claude/plugin-design/blender/knob_1176_v5.py` |
| `layout.json` | The single source of truth for every position, size, label and scale on the panel, in the 892×390 logical space. | hand-written manifest with the kit |
| `PROVENANCE.md` | this note | — |

The source renders and the manifest came from the `pro-wave` branch, commits
`eb34775`, `fe40843`, `bb59b92` and `0172487` (the knob v4/v5 renders are on the two before
them), under `claude/plugin-design/kit-1176/`. They were brought into this branch explicitly
so the delivery line owns the files it builds. The comparison render
`reference_composite.png` and the assembler `assemble_reference.py` stay under `claude/` as
design references and are not compiled into the app.

**Licence:** these files are part of Pro Wave and carry the same licence as the
`prowave-app` crate, GPL-3.0-or-later (see `LICENSE` at the repository root). The artwork is
the project's own; "1176" describes the classic circuit the model follows, and the shipped
faceplate uses Pro Wave's own wording ("PEAK LIMITER", "FET 76"), not another maker's name.

**Rules kept:** no reference photograph is in this directory or in the build; no text is baked
into either PNG (all labels are drawn through the app's font); the fonts used on the faceplate
are the app's own bundled Inter, so the faceplate cannot carry another vendor's typeface.

`include_bytes!`/`include_str!` in `src/analog_ui.rs` keeps every file below in the build, and
`build.rs` compiles `layout.json` into the layout table the code uses, so the packed crate can
never drift from the manifest.
