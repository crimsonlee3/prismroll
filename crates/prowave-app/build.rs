//! Build steps for the app crate.
//!
//! 1. **The FET 76 kit layout.** `assets/1176/layout.json` is the single source of truth for
//!    every control's position, size, scale and label on the 1176 faceplate. This script
//!    parses it and writes a Rust table to `OUT_DIR/kit1176_layout.rs`, which
//!    `src/analog_ui.rs` includes. Nothing in the drawing code hand-copies a coordinate, and
//!    a manifest edit cannot be forgotten: the table is rebuilt whenever the manifest changes
//!    (`cargo:rerun-if-changed`), and the test
//!    `analog_ui::tests::the_kit_layout_manifest_is_what_the_code_draws` parses the same JSON
//!    at test time and compares it with the compiled table, so a broken generator fails a
//!    test instead of shipping.
//! 2. Windows only: embeds the Pro Wave icon and product name in `prowave.exe`, so Explorer,
//!    shortcuts and taskbar pins show the logo. Other targets set their icons at run time
//!    (`ViewportBuilder::with_icon`) or through their package files (dist/linux, dist/macos).
use std::fmt::Write as _;

fn main() {
    kit_layout();
    // 3. The Slint test front end (`--features slint-ui`): compile its markup.
    #[cfg(feature = "slint-ui")]
    slint_build::compile("ui/slint/main.slint").expect("the Slint markup compiles");
    println!("cargo:rerun-if-changed=build.rs");

    println!("cargo:rerun-if-changed=assets/prowave.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/prowave.ico")
        .set("ProductName", "Pro Wave")
        .set("FileDescription", "Pro Wave");
    // An icon is not worth failing a build over (e.g. no Windows SDK resource compiler).
    if let Err(e) = res.compile() {
        println!("cargo:warning=could not embed the Windows icon: {e}");
    }
}

/// The manifest path, relative to the crate root.
const KIT_MANIFEST: &str = "assets/1176/layout.json";

/// Turns the 1176 kit manifest into the Rust table `src/analog_ui.rs` draws from.
fn kit_layout() {
    println!("cargo:rerun-if-changed={KIT_MANIFEST}");
    let root =
        std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let source = std::fs::read_to_string(root.join(KIT_MANIFEST))
        .unwrap_or_else(|e| panic!("cannot read {KIT_MANIFEST}: {e}"));
    let m: serde_json::Value = serde_json::from_str(&source)
        .unwrap_or_else(|e| panic!("cannot parse {KIT_MANIFEST}: {e}"));
    let code = emit(&m);
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"))
        .join("kit1176_layout.rs");
    std::fs::write(&out, code).unwrap_or_else(|e| panic!("cannot write {}: {e}", out.display()));
}

/// A number as a Rust float literal (`892.0`, `0.53`, `-135.0`), so the generated constants
/// have the manifest's `f32` type without a cast in the drawing code.
fn fl(v: f32) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    write!(s, "{v:?}").expect("write to string");
    s
}

/// A JSON number as `f32` (the manifest is all f32 geometry).
fn f32_of(v: &serde_json::Value, what: &str) -> f32 {
    v.as_f64()
        .unwrap_or_else(|| panic!("{what}: expected a number, got {v}")) as f32
}

/// A `[x, y]` JSON array.
fn pair(v: &serde_json::Value, what: &str) -> (f32, f32) {
    let a = v
        .as_array()
        .unwrap_or_else(|| panic!("{what}: expected an array"));
    assert_eq!(a.len(), 2, "{what}: expected two numbers, got {v}");
    (f32_of(&a[0], what), f32_of(&a[1], what))
}

/// The first `#rrggbb` colour in a manifest string.
fn colour(v: &serde_json::Value, what: &str) -> (u8, u8, u8) {
    let s = v
        .as_str()
        .unwrap_or_else(|| panic!("{what}: expected a string"));
    let at = s
        .find('#')
        .unwrap_or_else(|| panic!("{what}: no #rrggbb colour in {s:?}"));
    let hex = &s[at + 1..];
    assert!(hex.len() >= 6, "{what}: colour {s:?} is not #rrggbb");
    let channel = |i: usize| {
        u8::from_str_radix(&hex[i..i + 2], 16)
            .unwrap_or_else(|_| panic!("{what}: bad colour {s:?}"))
    };
    (channel(0), channel(2), channel(4))
}

/// Every number directly in front of `marker` in a manifest sentence, in reading order. The
/// prose fields are the kit's spec for the parts it does not give as numbers (the VU's needle,
/// red zone and bezel are described in words); reading them here keeps those numbers in the
/// manifest too, and a sentence the generator cannot read fails the build with its field name.
fn numbers_before(s: &str, marker: &str) -> Vec<f32> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(rel) = s[from..].find(marker) {
        let at = from + rel;
        let before = s[..at].trim_end();
        let start = before
            .rfind(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
            .map_or(0, |i| i + 1);
        if let Ok(v) = before[start..].trim().parse::<f32>() {
            found.push(v);
        }
        from = at + marker.len();
    }
    found
}

/// The first number in front of `marker` in a manifest sentence, e.g. `0.16` in
/// `"0.16*face_height"`.
fn number_before(v: &serde_json::Value, marker: &str, what: &str) -> f32 {
    let s = v
        .as_str()
        .unwrap_or_else(|| panic!("{what}: expected a string"));
    *numbers_before(s, marker)
        .first()
        .unwrap_or_else(|| panic!("{what}: no number in front of {marker:?} in {s:?}"))
}

/// The dial labels for a knob, from its `dial` sentence in the manifest.
///
/// The kit's sentence names the numbers; the hardware prints them clockwise from the fully
/// counter-clockwise end, which on a 1176-style unit is the attenuator's infinity mark:
/// `∞, 48, 36, …, 0` for the gain dials and `1 … 7` for the stepped attack/release dials.
fn dial_labels(v: &serde_json::Value, what: &str) -> Vec<String> {
    let s = v
        .as_str()
        .unwrap_or_else(|| panic!("{what}: expected a string"));
    if s.contains("infinity") {
        // "labels 0 6 12 18 24 30 36 48 and infinity": the numbers run up to the maximum, so
        // clockwise from the minimum they read infinity, then the numbers from the top down.
        let mut numbers = Vec::new();
        let mut current = String::new();
        for c in s.chars() {
            if c.is_ascii_digit() {
                current.push(c);
            } else if !current.is_empty() {
                numbers.push(std::mem::take(&mut current));
            }
        }
        if !current.is_empty() {
            numbers.push(current);
        }
        assert!(
            numbers.len() >= 2,
            "{what}: expected a number scale in {s:?}"
        );
        numbers.reverse();
        let mut labels = vec!["∞".to_string()];
        labels.extend(numbers);
        return labels;
    }
    // "numbers 1..7 around": an inclusive range.
    let at = s
        .find("..")
        .unwrap_or_else(|| panic!("{what}: expected \"a..b\" scale in {s:?}"));
    let start_digits = s[..at]
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |i| i + 1);
    let from: u32 = s[start_digits..at]
        .trim()
        .parse()
        .unwrap_or_else(|_| panic!("{what}: bad range start in {s:?}"));
    let after = &s[at + 2..];
    let end = after
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(after.len());
    let to: u32 = after[..end]
        .trim()
        .parse()
        .unwrap_or_else(|_| panic!("{what}: bad range end in {s:?}"));
    assert!(from <= to, "{what}: backwards range in {s:?}");
    (from..=to).map(|n| n.to_string()).collect()
}

/// Writes the compiled layout table.
fn emit(m: &serde_json::Value) -> String {
    let mut c = String::new();
    writeln!(
        c,
        "// Generated by build.rs from {KIT_MANIFEST} — do not edit by hand.\n\
         // Every number here comes from the kit manifest; change the manifest and rebuild."
    )
    .expect("write to string");

    // The logical surface (the panel art is exactly this size at 2×).
    let (w, h) = pair(&m["logical_size"], "logical_size");
    let (w, h) = (fl(w), fl(h));
    writeln!(
        c,
        "/// The unit's logical coordinate space, in points (the 892×390 of the kit)."
    )
    .expect("string");
    writeln!(c, "pub const LOGICAL_W: f32 = {w};").expect("string");
    writeln!(c, "pub const LOGICAL_H: f32 = {h};").expect("string");

    // The knob sprite's own pixel metrics: the manifest's skirt diameter and the sprite file.
    let body = &m["assets"]["knob_body"];
    let (sprite_w, sprite_h) = pair(&body["size_px"], "assets.knob_body.size_px");
    assert_eq!(sprite_w, sprite_h, "the knob sprite must be square");
    let sprite_w = fl(sprite_w);
    writeln!(c, "\n/// The knob sprite's file width in pixels.").expect("string");
    writeln!(c, "pub const KNOB_SPRITE_PX: f32 = {sprite_w};").expect("string");
    writeln!(
        c,
        "/// The skirt diameter inside the knob sprite, in its own pixels."
    )
    .expect("string");
    writeln!(
        c,
        "pub const KNOB_SPRITE_SKIRT_PX: f32 = {};",
        fl(f32_of(
            &body["skirt_diameter_px"],
            "assets.knob_body.skirt_diameter_px"
        ))
    )
    .expect("string");

    // The pointer overlay (drawn in code on top of the unrotated sprite).
    let p = &m["pointer"];
    let (from, to) = (
        fl(f32_of(&p["from_skirt_radius"], "pointer.from_skirt_radius")),
        fl(f32_of(&p["to_skirt_radius"], "pointer.to_skirt_radius")),
    );
    let width_fraction = fl(f32_of(
        &p["width_fraction_of_skirt_diameter"],
        "pointer.width_fraction_of_skirt_diameter",
    ));
    let (sweep_from, sweep_to) = pair(&p["sweep_degrees"], "pointer.sweep_degrees");
    let (sweep_from, sweep_to) = (fl(sweep_from), fl(sweep_to));
    let (pr, pg, pb) = colour(&p["color"], "pointer.color");
    writeln!(
        c,
        "\n/// The pointer overlay: a line over the knob sprite, rotated to the value."
    )
    .expect("string");
    writeln!(c, "#[derive(Clone, Copy)]").expect("string");
    writeln!(c, "pub struct KitPointer {{").expect("string");
    writeln!(
        c,
        "    /// Distance from the centre, as a fraction of the skirt radius."
    )
    .expect("string");
    writeln!(c, "    pub from: f32,").expect("string");
    writeln!(
        c,
        "    /// Distance from the centre, as a fraction of the skirt radius."
    )
    .expect("string");
    writeln!(c, "    pub to: f32,").expect("string");
    writeln!(
        c,
        "    /// The line width, as a fraction of the skirt diameter."
    )
    .expect("string");
    writeln!(c, "    pub width_fraction: f32,").expect("string");
    writeln!(c, "    /// The line colour.").expect("string");
    writeln!(c, "    pub ink: (u8, u8, u8),").expect("string");
    writeln!(
        c,
        "    /// The pointer's sweep in degrees; 0 is straight up."
    )
    .expect("string");
    writeln!(c, "    pub sweep: (f32, f32),").expect("string");
    writeln!(c, "}}").expect("string");
    writeln!(
        c,
        "pub const POINTER: KitPointer = KitPointer {{ from: {from}, to: {to}, width_fraction: {width_fraction}, ink: ({pr}, {pg}, {pb}), sweep: ({sweep_from}, {sweep_to}) }};"
    )
    .expect("string");

    // The four knobs.
    let knobs = m["knobs"]
        .as_array()
        .unwrap_or_else(|| panic!("knobs: expected an array"));
    assert!(!knobs.is_empty(), "knobs: empty");
    writeln!(
        c,
        "\n/// One kit knob: where it sits on the logical surface, how big its skirt is, which"
    )
    .expect("string");
    writeln!(
        c,
        "/// engine parameter it drives, and the labels printed around its dial."
    )
    .expect("string");
    writeln!(c, "#[derive(Clone, Copy)]").expect("string");
    writeln!(c, "pub struct KitKnob {{").expect("string");
    writeln!(c, "    pub id: &'static str,").expect("string");
    writeln!(c, "    pub cx: f32,").expect("string");
    writeln!(c, "    pub cy: f32,").expect("string");
    writeln!(
        c,
        "    /// The skirt diameter in logical points (the hit target is this plus 6 px a side)."
    )
    .expect("string");
    writeln!(c, "    pub skirt: f32,").expect("string");
    writeln!(c, "    /// The engine parameter name in the manifest; `analog_ui::kit_param` maps it to an index.").expect("string");
    writeln!(c, "    pub param: &'static str,").expect("string");
    writeln!(c, "    /// The dial's labels, clockwise from the minimum.").expect("string");
    writeln!(c, "    pub labels: &'static [&'static str],").expect("string");
    writeln!(c, "}}").expect("string");
    writeln!(c, "pub const KNOBS: [KitKnob; {}] = [", knobs.len()).expect("string");
    // Dial labels, in order, so a knob may say "same as input" (the kit reuses the gain dial
    // on both level knobs) instead of repeating the sentence.
    let mut known: Vec<(String, Vec<String>)> = Vec::new();
    for (i, k) in knobs.iter().enumerate() {
        let what = format!("knobs[{i}]");
        let id = k["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{what}.id: expected a string"));
        let (cx, cy) = pair(&k["center"], &format!("{what}.center"));
        let (cx, cy) = (fl(cx), fl(cy));
        let skirt = fl(f32_of(
            &k["skirt_diameter"],
            &format!("{what}.skirt_diameter"),
        ));
        let param = k["param"]
            .as_str()
            .unwrap_or_else(|| panic!("{what}.param: expected a string"));
        let dial = k["dial"]
            .as_str()
            .unwrap_or_else(|| panic!("{what}.dial: expected a string"));
        let labels = if let Some(other) = dial.strip_prefix("same as ") {
            known
                .iter()
                .find(|(name, _)| name == other.trim())
                .map(|(_, labels)| labels.clone())
                .unwrap_or_else(|| panic!("{what}.dial: no knob with id {other:?} before it"))
        } else {
            dial_labels(&k["dial"], &format!("{what}.dial"))
        };
        known.push((id.to_string(), labels.clone()));
        let labels = labels
            .iter()
            .map(|s| format!("{s:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(
            c,
            "    KitKnob {{ id: {id:?}, cx: {cx}, cy: {cy}, skirt: {skirt}, param: {param:?}, labels: &[{labels}] }},"
        )
        .expect("string");
    }
    writeln!(c, "];").expect("string");

    // The ratio buttons.
    let b = &m["ratio_buttons"];
    let labels: Vec<String> = b["labels"]
        .as_array()
        .unwrap_or_else(|| panic!("ratio_buttons.labels: expected an array"))
        .iter()
        .map(|v| {
            v.as_str()
                .unwrap_or_else(|| panic!("ratio_buttons.labels: expected strings"))
                .to_string()
        })
        .collect();
    let labels = labels
        .iter()
        .map(|s| format!("{s:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let (bw, bh) = pair(&b["size"], "ratio_buttons.size");
    let (bw, bh) = (fl(bw), fl(bh));
    let (lr, lg, lb) = colour(&b["lit_color"], "ratio_buttons.lit_color");
    let (dr, dg, db) = colour(&b["body"], "ratio_buttons.body");
    writeln!(
        c,
        "\n/// The ratio radio group: `count` buttons down the column, one lit at a time."
    )
    .expect("string");
    writeln!(c, "#[derive(Clone, Copy)]").expect("string");
    writeln!(c, "pub struct KitRatio {{").expect("string");
    writeln!(c, "    /// The column's centre x on the logical surface.").expect("string");
    writeln!(c, "    pub x: f32,").expect("string");
    writeln!(c, "    /// The top edge of the first button.").expect("string");
    writeln!(c, "    pub y_first: f32,").expect("string");
    writeln!(
        c,
        "    /// The distance from one button's top edge to the next."
    )
    .expect("string");
    writeln!(c, "    pub pitch: f32,").expect("string");
    writeln!(c, "    pub count: usize,").expect("string");
    writeln!(c, "    pub w: f32,").expect("string");
    writeln!(c, "    pub h: f32,").expect("string");
    writeln!(
        c,
        "    /// The labels' centre x (left of the buttons, as the hardware prints them)."
    )
    .expect("string");
    writeln!(c, "    pub labels_x: f32,").expect("string");
    writeln!(c, "    /// The labels, top to bottom.").expect("string");
    writeln!(c, "    pub labels: &'static [&'static str],").expect("string");
    writeln!(c, "    pub lit: (u8, u8, u8),").expect("string");
    writeln!(c, "    pub body: (u8, u8, u8),").expect("string");
    writeln!(c, "}}").expect("string");
    writeln!(
        c,
        "pub const RATIO: KitRatio = KitRatio {{ x: {}, y_first: {}, pitch: {}, count: {}, w: {bw}, h: {bh}, labels_x: {}, labels: &[{labels}], lit: ({lr}, {lg}, {lb}), body: ({dr}, {dg}, {db}) }};",
        fl(f32_of(&b["x"], "ratio_buttons.x")),
        fl(f32_of(&b["y_first"], "ratio_buttons.y_first")),
        fl(f32_of(&b["pitch"], "ratio_buttons.pitch")),
        b["count"].as_u64().unwrap_or_else(|| panic!("ratio_buttons.count: expected a count")) as usize,
        fl(f32_of(&b["labels_x"], "ratio_buttons.labels_x")),
    )
    .expect("string");

    // The VU meter's geometry and its printed scale.
    let v = &m["vu"];
    let (vx, vy, vw, vh) = {
        let a = v["rect"]
            .as_array()
            .unwrap_or_else(|| panic!("vu.rect: expected an array"));
        assert_eq!(a.len(), 4, "vu.rect: expected four numbers");
        (
            f32_of(&a[0], "vu.rect"),
            f32_of(&a[1], "vu.rect"),
            f32_of(&a[2], "vu.rect"),
            f32_of(&a[3], "vu.rect"),
        )
    };
    let (vx, vy, vw, vh) = (fl(vx), fl(vy), fl(vw), fl(vh));
    let majors: Vec<String> = v["arc_scale_db"]
        .as_array()
        .unwrap_or_else(|| panic!("vu.arc_scale_db: expected an array"))
        .iter()
        .map(|x| fl(f32_of(x, "vu.arc_scale_db")))
        .collect();
    let db_to_angle = v["db_to_angle_deg_from_vertical"]
        .as_object()
        .unwrap_or_else(|| panic!("vu.db_to_angle_deg_from_vertical: expected an object"));
    let mut angles: Vec<f32> = Vec::with_capacity(majors.len());
    for db in &majors {
        let key = if db.ends_with(".0") {
            db[..db.len() - 2].to_string()
        } else {
            db.clone()
        };
        let angle = db_to_angle
            .get(&key)
            .or_else(|| db_to_angle.get(db))
            .unwrap_or_else(|| panic!("vu.db_to_angle_deg_from_vertical: no angle for {key} dB"));
        angles.push(f32_of(
            angle,
            &format!("vu.db_to_angle_deg_from_vertical.{key}"),
        ));
    }
    let majors = majors.join(", ");
    let angles = angles.iter().map(|a| fl(*a)).collect::<Vec<_>>().join(", ");
    let pivot_below = fl(number_before(&v["pivot"], "*face_height", "vu.pivot"));
    let needle_len = fl(number_before(&v["needle"], "*face_height", "vu.needle"));
    let needle_width = fl(number_before(&v["needle"], "logical px", "vu.needle"));
    let needle_ink = colour(&v["needle"], "vu.needle");
    let ballistics = fl(number_before(&v["needle"], " ms", "vu.needle"));
    let red_band = {
        let s = v["red_zone"]
            .as_str()
            .unwrap_or_else(|| panic!("vu.red_zone: expected a string"));
        // "arc band from 0 dB (36 deg) to +3 (46 deg), colour #b8392b, 3px"
        let degrees = numbers_before(s, "deg");
        let first = *degrees
            .first()
            .unwrap_or_else(|| panic!("vu.red_zone: no angles in {s:?}"));
        let last = *degrees.get(1).unwrap_or(&first);
        (fl(first), fl(last))
    };
    let red_ink = colour(&v["red_zone"], "vu.red_zone");
    let red_width = fl(number_before(&v["red_zone"], "px", "vu.red_zone"));
    let bezel = fl(number_before(&v["bezel"], "px", "vu.bezel"));
    let face_hex = v["face"]
        .as_str()
        .unwrap_or_else(|| panic!("vu.face: expected a string"));
    let mut colors = Vec::new();
    let mut rest = face_hex;
    while let Some(at) = rest.find('#') {
        let hex = &rest[at..];
        if hex.len() >= 7 {
            colors.push(hex[1..7].to_string());
            rest = &hex[7..];
        } else {
            break;
        }
    }
    assert!(
        colors.len() >= 2,
        "vu.face: expected two #rrggbb colours, got {face_hex:?}"
    );
    let hex_rgb = |s: &str| {
        (
            u8::from_str_radix(&s[0..2], 16).expect("hex"),
            u8::from_str_radix(&s[2..4], 16).expect("hex"),
            u8::from_str_radix(&s[4..6], 16).expect("hex"),
        )
    };
    let (ftr, ftg, ftb) = hex_rgb(&colors[0]);
    let (fbr, fbg, fbb) = hex_rgb(&colors[1]);
    let scale_outer = fl(f32_of(&v["scale_radius_outer"], "vu.scale_radius_outer"));
    let scale_inner = fl(f32_of(&v["scale_radius_inner"], "vu.scale_radius_inner"));
    let number_radius = fl(f32_of(&v["number_radius"], "vu.number_radius"));
    let minor = number_before(&v["minor_ticks"], " small", "vu.minor_ticks") as u32;
    writeln!(
        c,
        "\n/// The VU meter: a code-drawn face with its printed scale, red zone and needle."
    )
    .expect("string");
    writeln!(
        c,
        "/// Angles are in degrees from straight up; radii are fractions of the face height."
    )
    .expect("string");
    writeln!(c, "#[derive(Clone, Copy)]").expect("string");
    writeln!(c, "pub struct KitVu {{").expect("string");
    writeln!(c, "    pub x: f32,").expect("string");
    writeln!(c, "    pub y: f32,").expect("string");
    writeln!(c, "    pub w: f32,").expect("string");
    writeln!(c, "    pub h: f32,").expect("string");
    writeln!(
        c,
        "    /// The major marks, in dB (left to right on the scale)."
    )
    .expect("string");
    writeln!(c, "    pub majors: &'static [f32],").expect("string");
    writeln!(
        c,
        "    /// Their angles, in degrees from straight up (negative is left)."
    )
    .expect("string");
    writeln!(c, "    pub angles: &'static [f32],").expect("string");
    writeln!(c, "    /// The dB the red zone starts at.").expect("string");
    writeln!(c, "    pub red_from_db: f32,").expect("string");
    writeln!(
        c,
        "    /// The red band's two angles, in degrees from straight up."
    )
    .expect("string");
    writeln!(c, "    pub red_band: (f32, f32),").expect("string");
    writeln!(c, "    pub red: (u8, u8, u8),").expect("string");
    writeln!(c, "    pub red_width: f32,").expect("string");
    writeln!(c, "    pub scale_outer: f32,").expect("string");
    writeln!(c, "    pub scale_inner: f32,").expect("string");
    writeln!(c, "    pub number_radius: f32,").expect("string");
    writeln!(
        c,
        "    /// The needle pivot, this fraction of the face height below the face's bottom edge."
    )
    .expect("string");
    writeln!(c, "    pub pivot_below: f32,").expect("string");
    writeln!(
        c,
        "    /// The needle's length from the pivot, in face heights."
    )
    .expect("string");
    writeln!(c, "    pub needle_len: f32,").expect("string");
    writeln!(c, "    pub needle_width: f32,").expect("string");
    writeln!(c, "    pub needle_ink: (u8, u8, u8),").expect("string");
    writeln!(
        c,
        "    /// The needle's settling time constant, in milliseconds."
    )
    .expect("string");
    writeln!(c, "    pub ballistics_ms: f32,").expect("string");
    writeln!(c, "    /// The black bezel's width around the face.").expect("string");
    writeln!(c, "    pub bezel: f32,").expect("string");
    writeln!(
        c,
        "    /// The printed face's vertical gradient, top to bottom."
    )
    .expect("string");
    writeln!(c, "    pub face_top: (u8, u8, u8),").expect("string");
    writeln!(c, "    pub face_bottom: (u8, u8, u8),").expect("string");
    writeln!(
        c,
        "    /// The small ticks between each pair of major marks."
    )
    .expect("string");
    writeln!(c, "    pub minor: u32,").expect("string");
    writeln!(c, "}}").expect("string");
    writeln!(
        c,
        "pub const VU: KitVu = KitVu {{ x: {vx}, y: {vy}, w: {vw}, h: {vh}, majors: &[{majors}], angles: &[{angles}], red_from_db: {}, red_band: ({}, {}), red: ({}, {}, {}), red_width: {red_width}, scale_outer: {scale_outer}, scale_inner: {scale_inner}, number_radius: {number_radius}, pivot_below: {pivot_below}, needle_len: {needle_len}, needle_width: {needle_width}, needle_ink: ({}, {}, {}), ballistics_ms: {ballistics}, bezel: {bezel}, face_top: ({ftr}, {ftg}, {ftb}), face_bottom: ({fbr}, {fbg}, {fbb}), minor: {minor} }};",
        fl(f32_of(&v["red_zone_from_db"], "vu.red_zone_from_db")),
        red_band.0,
        red_band.1,
        red_ink.0,
        red_ink.1,
        red_ink.2,
        needle_ink.0,
        needle_ink.1,
        needle_ink.2,
    )
    .expect("string");

    // The silkscreen.
    let s = &m["silkscreen"];
    let silk: Vec<String> = s["labels"]
        .as_array()
        .unwrap_or_else(|| panic!("silkscreen.labels: expected an array"))
        .iter()
        .map(|v| {
            let a = v
                .as_array()
                .unwrap_or_else(|| panic!("silkscreen.labels: expected [text, x, y]"));
            assert_eq!(a.len(), 3, "silkscreen.labels: expected [text, x, y]");
            format!(
                "({:?}, {}, {})",
                a[0].as_str()
                    .unwrap_or_else(|| panic!("silkscreen.labels: expected text")),
                fl(f32_of(&a[1], "silkscreen.labels")),
                fl(f32_of(&a[2], "silkscreen.labels")),
            )
        })
        .collect();
    let (sr, sg, sb) = colour(&s["color"], "silkscreen.color");
    writeln!(
        c,
        "\n/// A line of the fixed hardware silkscreen (text, centre x, centre y)."
    )
    .expect("string");
    writeln!(c, "pub type KitSilk = (&'static str, f32, f32);").expect("string");
    writeln!(c, "pub const SILK: [KitSilk; {}] = [", silk.len()).expect("string");
    for line in silk {
        writeln!(c, "    {line},").expect("string");
    }
    writeln!(c, "];").expect("string");
    writeln!(c, "/// The silkscreen ink.").expect("string");
    writeln!(c, "pub const SILK_INK: (u8, u8, u8) = ({sr}, {sg}, {sb});").expect("string");

    c
}
