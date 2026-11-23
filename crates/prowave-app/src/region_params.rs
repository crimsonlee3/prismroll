//! Region parameters as edits: the Inspector's Region section, the Smart Tool's gain and fade
//! handles, the Fade and Mute tools and the region menu all change the same [`RegionParams`].
//!
//! **One path.** Every one of those edits goes through [`edit_regions`], with the list of
//! regions it changes. A parameter edit made on a region that is selected changes *every*
//! selected region — that is what "turn the gain up on a multi-selection" means, and it holds
//! for gain, fades, the fade curve, mute and reverse alike. The list is the selection when the
//! edited region is part of it, and the one region otherwise (a click on an unselected region
//! does its own edit alone, as in Logic).
//!
//! The Inspector edits a copy of the primary region's parameters and hands both copies here:
//! [`apply_inspector_edit`] copies every field that actually changed onto every selected
//! region, so fields the user did not touch keep each region's own value (three regions with
//! different fades keep their fades when only the gain moves). That function destructures
//! [`RegionParams`] without `..`, so a region parameter added to the struct stops the program
//! from compiling until it is handled here — a new parameter cannot quietly skip the
//! multi-selection.
use crate::model::{Project, RegionParams, MAX_REGION_GAIN, MIN_REGION_GAIN};
use crate::tracks_area::TracksView;

/// Applies `edit` to the parameters of every region in `regions`. `false` when nothing changed.
/// The caller decides when the engine hears it: a click (Mute, Remove Fade) bumps `song_rev`
/// now, while a drag bumps it once when it ends, as the Tracks area already does for gains and
/// trims — a rebuild on every frame of a drag would re-stream the audio.
pub(crate) fn edit_regions<F>(p: &mut Project, regions: &[(usize, usize)], mut edit: F) -> bool
where
    F: FnMut(usize, usize, &mut RegionParams),
{
    let mut changed = false;
    for &(t, r) in regions {
        let Some(region) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) else {
            continue;
        };
        let before = region.params;
        edit(t, r, &mut region.params);
        changed |= region.params != before;
    }
    changed
}

/// [`edit_regions`] over every selected region: the path every parameter edit takes when it is
/// made on the selection (the Smart Tool's gain and fade drags, the Fade and Mute tools, the
/// region menu and the Inspector).
pub(crate) fn edit_selected<F>(p: &mut Project, v: &TracksView, edit: F) -> bool
where
    F: FnMut(usize, usize, &mut RegionParams),
{
    edit_regions(p, &v.selection(), edit)
}

/// The regions an edit from region `(t, r)` changes: the selection when that region is in it,
/// the region alone otherwise.
fn targets(v: &TracksView, t: usize, r: usize) -> Vec<(usize, usize)> {
    if v.is_selected(t, r) {
        v.selection()
    } else {
        vec![(t, r)]
    }
}

/// The Smart Tool's gain band (and a drag in the file): `delta` dB on every selected region,
/// each kept inside Logic's region gain range. Returns whether anything moved.
pub(crate) fn add_gain_db(p: &mut Project, v: &TracksView, delta: f32) -> bool {
    if delta == 0.0 {
        return false;
    }
    edit_selected(p, v, |_, _, params| {
        params.gain_db = (params.gain_db + delta).clamp(MIN_REGION_GAIN, MAX_REGION_GAIN);
    })
}

/// A double-click on the gain band: every selected region goes back to 0 dB (Studio One), not
/// just the one under the pointer.
pub(crate) fn reset_gain(p: &mut Project, v: &TracksView) -> bool {
    edit_selected(p, v, |_, _, params| params.gain_db = 0.0)
}

/// The Smart Tool's fade corners and the Fade tool: the same `delta` in beats on every selected
/// region, clamped to each region's own length and to 0. Fades move in 1/16 notes, as they
/// always do (the caller rounds the primary region's value before taking its difference).
pub(crate) fn add_fade_beats(p: &mut Project, v: &TracksView, fade_in: bool, delta: f32) -> bool {
    if delta == 0.0 {
        return false;
    }
    // A region cannot fade for longer than it plays; each one's own length is its own limit.
    let lens: Vec<((usize, usize), f32)> = v
        .selection()
        .into_iter()
        .map(|(t, r)| {
            let max = p
                .tracks
                .get(t)
                .and_then(|tr| tr.regions.get(r))
                .map_or(0.0, |region| p.region_len_beats(region) as f32);
            ((t, r), max)
        })
        .collect();
    edit_selected(p, v, |t, r, params| {
        let max = lens
            .iter()
            .find(|(at, _)| *at == (t, r))
            .map_or(0.0, |(_, max)| *max);
        // Every selected region gets the same amount of fade; its own length is the only
        // difference, so a short region stops at its end instead of fading past it.
        let value = if fade_in {
            &mut params.fade_in
        } else {
            &mut params.fade_out
        };
        *value = (*value + delta).clamp(0.0, max);
    })
}

/// The fade curve handle: every selected region takes the curve the drag asks for.
pub(crate) fn set_fade_curve(
    p: &mut Project,
    v: &TracksView,
    curve: prowave_engine::FadeCurve,
) -> bool {
    edit_selected(p, v, |_, _, params| params.fade_curve = curve)
}

/// Option-click with the Fade tool: the fade in (or out) is removed from every selected region.
pub(crate) fn remove_fade(p: &mut Project, v: &TracksView, fade_in: bool) -> bool {
    edit_selected(p, v, |_, _, params| {
        if fade_in {
            params.fade_in = 0.0;
        } else {
            params.fade_out = 0.0;
        }
    })
}

/// The Mute tool and the region menu: the clicked region's new state (the opposite of its own)
/// goes to every selected region when the clicked one is in the selection (Logic).
pub(crate) fn toggle_mute(p: &mut Project, v: &TracksView, t: usize, r: usize) -> bool {
    let Some(mute) = p
        .tracks
        .get(t)
        .and_then(|tr| tr.regions.get(r))
        .map(|region| !region.params.mute)
    else {
        return false;
    };
    edit_regions(p, &targets(v, t, r), |_, _, params| params.mute = mute)
}

/// The region menu's Reverse: toggles every selected region (the clicked one's new state is its
/// own; the others follow it), like the Mute tool.
pub(crate) fn toggle_reverse(p: &mut Project, v: &TracksView, t: usize, r: usize) -> bool {
    let Some(reverse) = p
        .tracks
        .get(t)
        .and_then(|tr| tr.regions.get(r))
        .map(|region| !region.params.reverse)
    else {
        return false;
    };
    edit_regions(p, &targets(v, t, r), |_, _, params| {
        params.reverse = reverse
    })
}

/// What the Inspector changed: `base` is the primary region's parameters when the frame began
/// and `edited` the copy the controls moved, both for the same region. Every field that differs
/// between them is set on every selected region; the rest stay each region's own. Returns
/// whether anything changed.
pub(crate) fn apply_inspector_edit(
    p: &mut Project,
    v: &TracksView,
    base: &RegionParams,
    edited: &RegionParams,
) -> bool {
    if base == edited {
        return false;
    }
    edit_selected(p, v, |_, _, params| {
        copy_changed_fields(params, base, edited);
    })
}

/// Copies each of `edited`'s fields that differs from `base`'s onto `target`. The destructuring
/// pattern lists every field without `..` on purpose: adding a region parameter makes this stop
/// compiling until the Inspector's multi-selection path knows about it.
fn copy_changed_fields(target: &mut RegionParams, base: &RegionParams, edited: &RegionParams) {
    let RegionParams {
        mute: _,
        quantize: _,
        transpose: _,
        velocity: _,
        gain_db: _,
        fade_in: _,
        fade_out: _,
        fade_curve: _,
        reverse: _,
        crossfade: _,
    } = *edited;
    macro_rules! changed {
        ($($field:ident),+ $(,)?) => {
            $(
                if edited.$field != base.$field {
                    target.$field = edited.$field;
                }
            )+
        };
    }
    changed!(
        mute, quantize, transpose, velocity, gain_db, fade_in, fade_out, fade_curve, reverse,
        crossfade,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Project, RegionParams};
    use crate::tracks_area::TracksView;

    /// Three tracks, one region each, all selected: the multi-selection every edit here is about.
    fn three_selected() -> (Project, TracksView) {
        let mut p = Project::empty();
        let mut v = TracksView::default();
        for t in 0..3 {
            p.tracks.push(crate::model::Track::new(
                &format!("Track {t}"),
                crate::model::TrackKind::Instrument,
            ));
            p.add_empty_region(t, 1.0).expect("a region");
        }
        v.select_many(&[(0, 0), (1, 0), (2, 0)]);
        (p, v)
    }

    fn params(p: &Project) -> [RegionParams; 3] {
        [0, 1, 2].map(|t| p.tracks[t].regions[0].params)
    }

    #[test]
    fn a_gain_drag_moves_every_selected_region_by_the_same_amount() {
        let (mut p, v) = three_selected();
        // Different starting gains, as a real multi-selection has.
        p.tracks[0].regions[0].params.gain_db = 0.0;
        p.tracks[1].regions[0].params.gain_db = -3.0;
        p.tracks[2].regions[0].params.gain_db = 2.0;
        assert!(add_gain_db(&mut p, &v, 10.0));
        let after = params(&p);
        assert!((after[0].gain_db - 10.0).abs() < 1e-5);
        assert!(
            (after[1].gain_db - 7.0).abs() < 1e-5,
            "the delta, not a set"
        );
        assert!((after[2].gain_db - 12.0).abs() < 1e-5);
        // The Smart Tool clamps inside Logic's range, not past it.
        p.tracks[0].regions[0].params.gain_db = 20.0;
        add_gain_db(&mut p, &v, 10.0);
        assert!((p.tracks[0].regions[0].params.gain_db - MAX_REGION_GAIN).abs() < 1e-5);
    }

    #[test]
    fn a_fade_drag_adds_the_same_fade_time_to_every_selected_region() {
        let (mut p, v) = three_selected();
        assert!(add_fade_beats(&mut p, &v, true, 1.5));
        let after = params(&p);
        for (i, params) in after.iter().enumerate() {
            assert!((params.fade_in - 1.5).abs() < 1e-5, "region {i}");
        }
        // The fade out is a different parameter and stays where it was.
        assert!(after.iter().all(|params| params.fade_out == 0.0));
        // A second drag adds again; the fade out follows its own deltas.
        add_fade_beats(&mut p, &v, true, 0.5);
        add_fade_beats(&mut p, &v, false, 2.0);
        for params in params(&p) {
            assert!((params.fade_in - 2.0).abs() < 1e-5);
            assert!((params.fade_out - 2.0).abs() < 1e-5);
        }
    }

    #[test]
    fn the_mute_tool_sets_the_clicked_state_on_the_whole_selection() {
        let (mut p, v) = three_selected();
        p.tracks[1].regions[0].params.mute = true;
        // The clicked region is already muted: the whole selection unmutes.
        assert!(toggle_mute(&mut p, &v, 1, 0));
        assert!(params(&p).iter().all(|params| !params.mute));
        // And back: muting the third region mutes all three.
        assert!(toggle_mute(&mut p, &v, 2, 0));
        assert!(params(&p).iter().all(|params| params.mute));
        // A click on an unselected region mutes just that one and leaves the selection alone.
        let other = crate::model::Region {
            name: "other".into(),
            start_bar: 9.0,
            len_bars: 1.0,
            ..p.tracks[0].regions[0].clone()
        };
        p.tracks[0].regions.push(other);
        assert!(toggle_mute(&mut p, &v, 0, 1));
        assert!(
            !p.tracks[0].regions[1].params.mute,
            "the one region toggled"
        );
        assert!(
            p.tracks[1].regions[0].params.mute,
            "the selection is left alone"
        );
    }

    #[test]
    fn the_inspector_change_reaches_all_three_and_leaves_untouched_fields_alone() {
        let (mut p, v) = three_selected();
        p.tracks[0].regions[0].params.fade_in = 0.0;
        p.tracks[1].regions[0].params.fade_in = 2.0;
        p.tracks[2].regions[0].params.fade_in = 4.0;
        let base = p.tracks[0].regions[0].params;
        let mut edited = base;
        edited.gain_db = -6.0;
        assert!(apply_inspector_edit(&mut p, &v, &base, &edited));
        let after = params(&p);
        for params in after {
            assert_eq!(
                params.gain_db, -6.0,
                "the Inspector sets every selected region"
            );
        }
        // The fades were not dragged: each region keeps its own.
        assert_eq!(after[0].fade_in, 0.0);
        assert_eq!(after[1].fade_in, 2.0);
        assert_eq!(after[2].fade_in, 4.0);
    }

    #[test]
    fn every_inspector_parameter_reaches_the_selection() {
        // Each field the Inspector can move, one at a time, so a parameter that skips the
        // multi-selection path fails here.
        let fields: &[(&str, fn(&mut RegionParams))] = &[
            ("mute", |params| params.mute = true),
            ("quantize", |params| params.quantize = Some(0.25)),
            ("transpose", |params| params.transpose = 5),
            ("velocity", |params| params.velocity = -7),
            ("gain_db", |params| params.gain_db = -3.5),
            ("fade_in", |params| params.fade_in = 1.0),
            ("fade_out", |params| params.fade_out = 2.0),
            ("fade_curve", |params| {
                params.fade_curve = prowave_engine::FadeCurve::SCurve
            }),
            ("reverse", |params| params.reverse = true),
            ("crossfade", |params| params.crossfade = true),
        ];
        for (name, set) in fields {
            let (mut p, v) = three_selected();
            let base = p.tracks[0].regions[0].params;
            let mut edited = base;
            set(&mut edited);
            assert!(
                apply_inspector_edit(&mut p, &v, &base, &edited),
                "{name} is an edit"
            );
            let after = params(&p);
            for params in after {
                assert_eq!(params, edited, "{name} reached every selected region");
            }
        }
    }

    #[test]
    fn a_double_click_on_the_gain_resets_every_selected_region() {
        let (mut p, v) = three_selected();
        p.tracks[0].regions[0].params.gain_db = -4.0;
        p.tracks[1].regions[0].params.gain_db = 3.0;
        p.tracks[2].regions[0].params.gain_db = -12.0;
        assert!(reset_gain(&mut p, &v));
        assert!(params(&p).iter().all(|params| params.gain_db == 0.0));
    }

    #[test]
    fn removing_a_fade_removes_it_from_every_selected_region() {
        let (mut p, v) = three_selected();
        for t in 0..3 {
            p.tracks[t].regions[0].params.fade_in = 1.0;
            p.tracks[t].regions[0].params.fade_out = 2.0;
        }
        assert!(remove_fade(&mut p, &v, true));
        let after = params(&p);
        assert!(after.iter().all(|params| params.fade_in == 0.0));
        assert!(after.iter().all(|params| params.fade_out == 2.0));
    }
}
