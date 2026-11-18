// Copy of the generator kept with the converter. Build it inside an ML-Studio checkout (GPL-3.0):
//   cp make_auto_test.rs ML-Studio/tools/flp-dump/examples/ && cargo run --release -p flp-dump --example make_auto_test -- out.flp /abs/path/sample.wav
// Test fixture generator for the FL2Logic converter: one sampler channel "Lead" (insert 1) with notes,
// a channel-volume automation clip and a channel-pan automation clip, plus one insert-volume clip.
use os_model::*;
use os_flp::project::*;
fn ch(index: u16, name: &str, track: u16, kind: ChannelKind) -> Channel {
    Channel { index, kind, name: Some(name.into()), plugin: None, plugin_state: None, color: None, enabled: true,
        volume: 10000.0 / 12800.0, pan: 0.0, pitch_cents: 0, mixer_track: track, sample_path: None,
        layer_children: vec![], envelopes: Default::default(), rack: Default::default(), misc: Default::default(), sound: Default::default() }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).ok_or("usage: make_auto_test out.flp sample.wav")?;
    let wav = std::env::args().nth(2).ok_or("sample path")?;
    let mut lead = ch(0, "Lead", 1, ChannelKind::Sampler);
    lead.sample_path = Some(wav.into());
    let mut p = Project { ppq: 96, tempo: Some(120.0), current_pattern: Some(1),
        channels: vec![lead], ..Project::default() };
    p.patterns.push(Pattern { number: 1, name: Some("Loop".into()),
        notes: (0..16).map(|i| Note { length: 48, ..Note::step(0, i * 96) }).collect(), ..Pattern::default() });
    // channel volume: 0.78125 (100%) at beat 0 -> 0.25 at beat 8 -> 0.78125 at beat 16
    let mut a = new_automation(1, target::channel(0, 0), 0.78125, 16.0);
    a.points.insert(1, AutoPoint { beat: 8.0, value: 0.25, tension: 0.0, mode: AutoMode::Single, flag: 0 });
    p.automations.push(a);
    // channel pan: centre -> hard left (0.0) at beat 8 -> centre
    let mut b = new_automation(2, target::channel(0, 1), 0.5, 16.0);
    b.points.insert(1, AutoPoint { beat: 8.0, value: 0.0, tension: 0.0, mode: AutoMode::Single, flag: 0 });
    p.automations.push(b);
    for (i, n) in [(1u16, "Lead - Volume"), (2, "Lead - Panning")] { let mut c = ch(i, n, 0, ChannelKind::Automation); c.enabled = true; p.channels.push(c); }
    let mut arr = default_arrangement();
    arr.clips.push(Clip::new(0, 96 * 16, 0, ClipSource::Pattern(1)));
    arr.clips.push(Clip::new(0, 96 * 16, 1, ClipSource::Channel(1)));
    arr.clips.push(Clip::new(0, 96 * 16, 2, ClipSource::Channel(2)));
    p.arrangements.push(arr);
    // Write as FL 25.2.3 (80-byte playlist clips), the version the converter validates.
    let mut file = create(&p)?;
    for c in &mut file.chunks {
        if let os_flp::ChunkBody::Events(evs) = &mut c.body {
            for e in evs.iter_mut() {
                if e.id == 199 { e.value = os_flp::Value::var(b"25.2.3.4889\0".to_vec()); }
            }
        }
    }
    for c in &mut file.chunks {
        if let os_flp::ChunkBody::Events(evs) = &mut c.body {
            for e in evs.iter_mut() {
                if e.id == 233 {
                    let d = e.data().unwrap().to_vec();
                    assert_eq!(d.len() % 88, 0);
                    let mut o = Vec::new();
                    for r in d.chunks(88) { o.extend_from_slice(&r[..76]); o.extend_from_slice(&[0, 0, 0, 0]); }
                    e.value = os_flp::Value::var(o);
                }
            }
        }
    }
    let bytes = file.to_bytes()?;
    let back = load(&os_flp::FlpFile::parse(&bytes)?)?;
    assert_eq!(back.automations.len(), 2);
    std::fs::write(&out, bytes)?;
    println!("wrote {out}: {} channels, {} automation clips", back.channels.len(), back.automations.len());
    Ok(())
}
