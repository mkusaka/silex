//! Isolate the first GIF image and its control extensions before passing
//! data over a pipe. A decoder that stops early would otherwise leave
//! the writer blocked on the rest of a large animation.
fn palette(flags: u8) -> usize {
    if flags & 0x80 == 0 {
        0
    } else {
        3 * (2usize << usize::from(flags & 7))
    }
}
fn blocks(raw: &[u8], mut pos: usize) -> Option<usize> {
    loop {
        let n = usize::from(*raw.get(pos)?);
        pos += 1;
        if n == 0 {
            return Some(pos);
        }
        pos += n;
    }
}
pub(super) fn isolate(raw: &mut Vec<u8>) -> Option<()> {
    let mut pos = 13 + palette(*raw.get(10)?);
    loop {
        match *raw.get(pos)? {
            0x21 => pos = blocks(raw, pos + 2)?,
            0x2c => {
                let descriptor = raw.get(pos..pos + 10)?;
                for i in [5, 7] {
                    let dimension = u16::from_le_bytes([descriptor[i], descriptor[i + 1]]);
                    if !(1..=4096).contains(&dimension) {
                        return None;
                    }
                }
                let code = pos + 10 + palette(descriptor[9]);
                if !(2..=8).contains(raw.get(code)?) {
                    return None;
                }
                let end = blocks(raw, code + 1)?;
                raw.truncate(end);
                raw.push(0x3b);
                return Some(());
            }
            _ => return None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_control_palette_and_single_image() {
        // One transparent 1x1 image with a two-color global palette.
        let mut raw =
            b"GIF89a\x01\x00\x01\x00\x80\0\0\0\0\0\xff\xff\xff\x21\xf9\x04\x01\0\0\0\0".to_vec();
        let image = b"\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0";
        raw.extend_from_slice(image);
        let end = raw.len();
        for n in 0..end {
            assert!(isolate(&mut raw[..n].to_vec()).is_none());
        }
        raw.extend_from_slice(image);
        raw.push(0x3b);
        isolate(&mut raw).unwrap();
        assert_eq!(raw.len(), end + 1);
        assert_eq!(raw.last(), Some(&0x3b));
        raw[end - image.len() + 6] = 0x80;
        assert!(isolate(&mut raw).is_none());
    }
}
