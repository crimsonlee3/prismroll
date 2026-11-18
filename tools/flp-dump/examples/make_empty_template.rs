// Writes an empty project (default mixer, 140 BPM) as the factory template the app embeds.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).ok_or("usage: make_empty_template out.flp")?;
    let p = os_model::Project { ppq: 96, tempo: Some(140.0), ..os_model::Project::default() };
    let bytes = os_flp::project::create(&p)?.to_bytes()?;
    let back = os_flp::project::load(&os_flp::FlpFile::parse(&bytes)?)?;
    assert_eq!(back.ppq, 96);
    std::fs::write(&out, bytes)?;
    println!("wrote {out}");
    Ok(())
}
