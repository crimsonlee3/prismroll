//! The smallest FL Studio file reader the tools need: the PPQ from the `FLhd` chunk and the
//! variable-length events (id 192 and up) of the `FLdt` chunk. Pattern files for Arpeggiate, Chop
//! and Quantize are FL score files in this container. (The full FL project reader comes with FL
//! project import.)

/// The PPQ and the data events (`id`, bytes) of an FL file, or `None` if it is not one.
pub fn data_events(bytes: &[u8]) -> Option<(u32, Vec<(u8, &[u8])>)> {
    let u32_at = |o: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(o..o + 4)?.try_into().ok()?))
    };
    let mut ppq = 96;
    let mut events = Vec::new();
    let mut at = 0;
    let mut any = false;
    while at + 8 <= bytes.len() {
        let tag = &bytes[at..at + 4];
        let len = u32_at(at + 4)? as usize;
        let body = bytes.get(at + 8..at + 8 + len)?;
        match tag {
            b"FLhd" => {
                any = true;
                if body.len() >= 6 {
                    ppq = u32::from(u16::from_le_bytes([body[4], body[5]])).max(1);
                }
            }
            b"FLdt" => {
                any = true;
                let mut i = 0;
                while i < body.len() {
                    let id = body[i];
                    i += 1;
                    match id {
                        0..=63 => i += 1,
                        64..=127 => i += 2,
                        128..=191 => i += 4,
                        _ => {
                            let (mut n, mut shift) = (0usize, 0);
                            loop {
                                let b = *body.get(i)?;
                                i += 1;
                                n |= usize::from(b & 0x7f) << shift;
                                shift += 7;
                                if b & 0x80 == 0 || shift > 28 {
                                    break;
                                }
                            }
                            events.push((id, body.get(i..i + n)?));
                            i += n;
                        }
                    }
                }
            }
            _ => {}
        }
        at += 8 + len;
    }
    any.then_some((ppq, events))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ppq_and_data_events() {
        let mut f = Vec::new();
        f.extend_from_slice(b"FLhd");
        f.extend_from_slice(&6u32.to_le_bytes());
        f.extend_from_slice(&[0, 0, 1, 0, 192, 0]); // format, channels, PPQ 192
        let body = [1u8, 5, 65, 1, 2, 199, 3, b'4', b'.', b'0', 224, 2, 9, 8];
        f.extend_from_slice(b"FLdt");
        f.extend_from_slice(&(body.len() as u32).to_le_bytes());
        f.extend_from_slice(&body);
        let (ppq, ev) = data_events(&f).unwrap();
        assert_eq!(ppq, 192);
        assert_eq!(ev, vec![(199u8, &b"4.0"[..]), (224u8, &[9u8, 8][..])]);
        assert!(data_events(b"nope").is_none());
    }
}
