//! End-to-end: the engine feeds the GUI analyzer from its processing, and enabling a tap does
//! not make `process` allocate.
use prowave_engine::{Chain, Command, EngineCore, Fx, FxKind, Shared, MASTER_TRACK};
use std::sync::Arc;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn loudest(analyzer: &prowave_engine::analyzer::Analyzer) -> (f32, f32) {
    let mut best = (0.0f32, f32::NEG_INFINITY);
    for (i, &db) in analyzer.spectrum.bins().iter().enumerate() {
        if db > best.1 {
            best = (analyzer.spectrum.bin_hz(i), db);
        }
    }
    best
}

#[test]
fn a_tone_through_the_master_reaches_the_gui_and_processing_does_not_allocate() {
    const RATE: u32 = 48_000;
    let (mut tx, rx) = rtrb::RingBuffer::new(16);
    let (gtx, _grx) = rtrb::RingBuffer::new(8);
    let mut core = EngineCore::new(RATE, rx, gtx, Arc::new(Shared::new()));
    let mut analyzer = core
        .take_analyzer(MASTER_TRACK)
        .expect("one analyzer for the master strip");

    assert!(!analyzer.enabled(), "taps start off");
    analyzer.set_enabled(true);
    assert!(tx
        .push(Command::SetMasterInserts(Box::new(Chain::new(Vec::new()))))
        .is_ok());
    assert!(tx
        .push(Command::SetTestTone {
            hz: 1000.0,
            gain: 0.5,
        })
        .is_ok());

    let mut out = vec![0.0f32; 256];
    core.process(&mut out); // drains the commands
    for _ in 0..80 {
        assert_no_alloc::assert_no_alloc(|| core.process(&mut out));
    }

    analyzer.update();
    assert_eq!(
        analyzer.spectrum.bins().len(),
        prowave_engine::analyzer::BINS
    );
    assert_eq!(analyzer.spectrum.sample_rate(), RATE as f32);

    let (hz, db) = loudest(&analyzer);
    assert!(
        (hz - 1000.0).abs() <= RATE as f32 / 512.0,
        "the 1 kHz test tone peaks at {hz} Hz ({db} dB)"
    );
    assert!((db - (-6.02)).abs() < 2.0, "half-scale tone reads {db} dB");

    assert!((analyzer.history.peak() - 0.5).abs() < 0.02);
    assert!((analyzer.history.rms() - 0.5 / 2f32.sqrt()).abs() < 0.02);
    assert_eq!(analyzer.history.reduction_db(), 0.0);
    assert!(!analyzer.history.trace().is_empty(), "GR trace has points");
    assert_eq!(
        analyzer.history.trace().len(),
        analyzer.history.level_trace().len()
    );
    let newest = analyzer.history.trace().last().copied();
    assert_eq!(newest, Some((0.0, 0.0)));
    assert!(analyzer.history.span_seconds() > 0.0);
}

#[test]
fn watching_a_slot_taps_that_insert_not_the_whole_chain() {
    const RATE: u32 = 48_000;
    let (mut tx, rx) = rtrb::RingBuffer::new(16);
    let (gtx, _grx) = rtrb::RingBuffer::new(8);
    let mut core = EngineCore::new(RATE, rx, gtx, Arc::new(Shared::new()));
    let mut analyzer = core
        .take_analyzer(MASTER_TRACK)
        .expect("one analyzer for the master strip");
    analyzer.set_enabled(true);

    // Two equalisers on the master: the first lifts the default 1 kHz bell (band 5) by 18 dB,
    // the second cuts it by 18 dB. A slot-0 tap must see the lifted signal, a slot-1 tap only
    // the input.
    let gain = prowave_engine::eq::index(5, prowave_engine::eq::field::GAIN);
    let mut boost = FxKind::ChannelEq.defaults();
    boost[gain] = 18.0;
    let mut cut = FxKind::ChannelEq.defaults();
    cut[gain] = -18.0;
    let chain = Chain::new(vec![
        Fx::new(FxKind::ChannelEq, boost, false, RATE as f32),
        Fx::new(FxKind::ChannelEq, cut, false, RATE as f32),
    ]);
    assert!(tx.push(Command::SetMasterInserts(Box::new(chain))).is_ok());
    assert!(tx
        .push(Command::SetTestTone {
            hz: 1000.0,
            gain: 0.1,
        })
        .is_ok());

    let mut out = vec![0.0f32; 256];
    core.process(&mut out); // drains the commands

    analyzer.watch_slot(0);
    for _ in 0..100 {
        core.process(&mut out);
    }
    analyzer.update();
    let (_, boosted_db) = loudest(&analyzer);
    let boosted_peak = analyzer.history.output_peak();

    analyzer.watch_slot(1);
    for _ in 0..100 {
        core.process(&mut out);
    }
    analyzer.update();
    let (_, cut_db) = loudest(&analyzer);
    let cut_peak = analyzer.history.output_peak();

    assert_eq!(analyzer.watched_slot(), Some(1));
    assert!(
        boosted_db > cut_db + 10.0,
        "slot 0 {boosted_db} dB vs slot 1 {cut_db} dB"
    );
    assert!(
        boosted_peak > cut_peak * 2.0,
        "slot 0 peak {boosted_peak} vs slot 1 peak {cut_peak}"
    );
}

#[test]
fn a_spectral_eq_publishes_its_per_bin_gain_through_the_tap() {
    use prowave_engine::eq::{self, field, SPECTRAL_MODE, SPECTRAL_RESOLUTION};
    const RATE: u32 = 48_000;
    let (mut tx, rx) = rtrb::RingBuffer::new(16);
    let (gtx, _grx) = rtrb::RingBuffer::new(8);
    let mut core = EngineCore::new(RATE, rx, gtx, Arc::new(Shared::new()));
    let mut analyzer = core
        .take_analyzer(MASTER_TRACK)
        .expect("one analyzer for the master strip");
    analyzer.set_enabled(true);
    analyzer.watch_slot(0);

    // One 1 kHz bell in spectral mode, ducking by up to 12 dB above -30 dBFS.
    let mut params = FxKind::ChannelEq.defaults();
    for band in 0..eq::BANDS {
        params[eq::index(band, field::ON)] = 0.0;
    }
    params[eq::index(0, field::ON)] = 1.0;
    params[eq::index(0, field::TYPE)] = 0.0;
    params[eq::index(0, field::FREQ)] = 1_000.0;
    params[eq::index(0, field::Q)] = 1.5;
    params[eq::index(0, field::DYN_RANGE)] = -12.0;
    params[eq::index(0, field::DYN_THRESHOLD)] = -30.0;
    params[SPECTRAL_MODE] = 1.0;
    params[SPECTRAL_RESOLUTION] = 1.0; // Medium
    assert!(tx
        .push(Command::SetMasterInserts(Box::new(Chain::new(vec![
            Fx::new(FxKind::ChannelEq, params, false, RATE as f32),
        ]))))
        .is_ok());
    assert!(tx
        .push(Command::SetTestTone {
            hz: 1_000.0,
            gain: 0.5,
        })
        .is_ok());

    let mut out = vec![0.0f32; 256];
    core.process(&mut out); // drains the commands
    for _ in 0..120 {
        assert_no_alloc::assert_no_alloc(|| core.process(&mut out));
    }
    analyzer.update();
    assert!(
        analyzer.spectral.active(),
        "the spectral EQ should publish an active curve; revision {}",
        analyzer.spectral.revision()
    );
    assert_eq!(
        analyzer.spectral.bins().len(),
        prowave_engine::spectral::DISPLAY_BINS
    );
    // The tone sits at 1 kHz, -6 dBFS, over the -30 dBFS threshold: the bins there duck by the
    // full 12 dB range (the curve is jagged from bin to bin, as the design asks, so look at the
    // strongest move in the band), and frequencies well outside the bell are untouched.
    let bins = analyzer.spectral.bins();
    let sample_hz = |d: usize| 20.0 * (20_000.0f32 / 20.0).powf(d as f32 / (bins.len() - 1) as f32);
    let mut deepest = 0.0f32;
    for (d, db) in bins.iter().enumerate() {
        if (700.0..=1_400.0).contains(&sample_hz(d)) {
            deepest = deepest.min(*db);
        }
    }
    assert!(
        (deepest + 12.0).abs() < 1.0,
        "the 1 kHz band should duck about 12 dB, deepest display bin {deepest:.2}"
    );
    let mut outside = 0.0f32;
    for (d, db) in bins.iter().enumerate() {
        if sample_hz(d) < 500.0 || sample_hz(d) > 2_000.0 {
            outside = outside.min(*db);
        }
    }
    assert!(
        outside > -0.5,
        "frequencies outside the bell should be untouched, got {outside:.2} dB"
    );
    assert!(analyzer.spectral.at_hz(1_000.0) < -2.0);
    // The static response the display draws on top is still the flat 0 dB curve.
    assert!(eq::response_db(&params, &[1_000.0], RATE as f32)[0].abs() < 1e-3);
}
