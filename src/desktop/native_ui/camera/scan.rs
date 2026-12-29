//! Frame-local detection only. No decoded payload is used as a device argument.
use super::{H, W};
#[derive(Debug, Clone)]
pub(super) struct Hit {
    pub kind: &'static str,
    pub payload: String,
    pub bounds: [f32; 4],
}
impl Hit {
    pub fn url(&self) -> Option<url::Url> {
        let url = url::Url::parse(self.payload.trim()).ok()?;
        (matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none())
        .then_some(url)
    }
    pub fn corners(&self, mirror: bool) -> [f32; 4] {
        let [left, top, right, bottom] = self.bounds;
        if mirror {
            [1. - right, top, 1. - left, bottom]
        } else {
            self.bounds
        }
    }
}

pub(super) fn detect(pixels: &[u8]) -> Option<Hit> {
    if pixels.len() != W * H * 4 {
        return None;
    }
    let gray: Vec<u8> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as u8)
        .collect();
    let mut scanner = quircs::Quirc::default();
    for code in scanner.identify(W, H, &gray).flatten() {
        let Ok(data) = code.decode() else { continue };
        let Ok(payload) = String::from_utf8(data.payload) else {
            continue;
        };
        if payload.trim().is_empty() || payload.len() > 4096 {
            continue;
        }
        let mut bounds = [1f32, 1., 0., 0.];
        for p in code.corners {
            let x = (p.x as f32 / W as f32).clamp(0., 1.);
            let y = (p.y as f32 / H as f32).clamp(0., 1.);
            bounds[0] = bounds[0].min(x);
            bounds[1] = bounds[1].min(y);
            bounds[2] = bounds[2].max(x);
            bounds[3] = bounds[3].max(y);
        }
        return Some(Hit {
            kind: "QR",
            payload,
            bounds,
        });
    }
    for y in [
        H / 2,
        H * 2 / 5,
        H * 3 / 5,
        H / 3,
        H * 2 / 3,
        H / 4,
        H * 3 / 4,
    ] {
        if let Some((payload, left, right)) = ean(&gray[y * W..(y + 1) * W]) {
            let center = y as f32 / H as f32;
            return Some(Hit {
                kind: "EAN-13",
                payload,
                bounds: [
                    left as f32 / W as f32,
                    center - 0.08,
                    right as f32 / W as f32,
                    center + 0.08,
                ],
            });
        }
    }
    None
}

// Black/white run lengths in units of one barcode module. A left G
// digit uses a reversed pattern. Six L/G parities encode the first digit.
const DIGITS: [[usize; 4]; 10] = [
    [3, 2, 1, 1],
    [2, 2, 2, 1],
    [2, 1, 2, 2],
    [1, 4, 1, 1],
    [1, 1, 3, 2],
    [1, 2, 3, 1],
    [1, 1, 1, 4],
    [1, 3, 1, 2],
    [1, 2, 1, 3],
    [3, 1, 1, 2],
];
const PARITY: [u8; 10] = [
    0, 0b001011, 0b001101, 0b001110, 0b010011, 0b011001, 0b011100, 0b010101, 0b010110, 0b011010,
];

fn decode(runs: &[usize]) -> Option<String> {
    let total = runs.iter().sum::<usize>();
    if runs.len() != 59 || total < 95 {
        return None;
    }
    let widths: Vec<_> = runs.iter().map(|n| (n * 95 + total / 2) / total).collect();
    if widths[..3] != [1; 3] || widths[27..32] != [1; 5] || widths[56..] != [1; 3] {
        return None;
    }
    let mut digits = [0usize; 13];
    let mut parity = 0u8;
    for (i, bars) in widths[3..27]
        .as_chunks::<4>()
        .0
        .iter()
        .chain(widths[32..56].as_chunks::<4>().0)
        .enumerate()
    {
        if i < 6 {
            parity <<= 1;
        }
        digits[i + 1] = if let Some(d) = DIGITS.iter().position(|d| d == bars) {
            d
        } else if i < 6 {
            parity |= 1;
            DIGITS.iter().position(|d| d.iter().rev().eq(bars))?
        } else {
            return None;
        };
    }
    digits[0] = PARITY.iter().position(|p| *p == parity)?;
    let checksum = digits
        .iter()
        .enumerate()
        .map(|(i, d)| d * if i % 2 == 0 { 1 } else { 3 })
        .sum::<usize>();
    checksum.is_multiple_of(10).then(|| {
        digits
            .into_iter()
            .map(|n| (b'0' + n as u8) as char)
            .collect()
    })
}
fn ean(row: &[u8]) -> Option<(String, usize, usize)> {
    let low = *row.iter().min()? as u16;
    let high = *row.iter().max()? as u16;
    if high - low < 64 {
        return None;
    }
    let threshold = ((low + high) / 2) as u8;
    let mut changes = Vec::new();
    let mut dark = false;
    for (x, v) in row.iter().enumerate() {
        if (*v < threshold) != dark {
            dark = !dark;
            changes.push(x)
        }
    }
    if dark {
        changes.push(row.len())
    }
    for edges in changes.windows(60).step_by(2) {
        let runs = edges.windows(2).map(|a| a[1] - a[0]).collect::<Vec<_>>();
        if let Some(s) = decode(&runs) {
            return Some((s, edges[0], edges[59]));
        }
    }
    None
}

pub(super) fn fixture() -> Vec<u8> {
    let mut frame = vec![255; W * H * 4];
    for (i, pixel) in frame.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = i % W;
        let y = i / W;
        let c = [
            (26 + x * 30 / W) as u8,
            (55 + y * 44 / H) as u8,
            (72 + x * 48 / W) as u8,
            255,
        ];
        if !(W / 5..W * 4 / 5).contains(&x) || !(H / 4..H * 3 / 4).contains(&y) {
            pixel.copy_from_slice(&c);
        }
    }
    let mut widths = vec![1; 3];
    for (i, d) in [7, 8, 0, 2, 0, 1, 6, 1, 6, 2, 2, 4].into_iter().enumerate() {
        if i == 6 {
            widths.extend([1; 5]);
        }
        let mut pattern = DIGITS[d];
        if i < 6 && PARITY[9] & (1 << (5 - i)) != 0 {
            pattern.reverse()
        }
        widths.extend(pattern);
    }
    widths.extend([1; 3]);
    let unit = W / 190;
    let mut x = (W - 95 * unit) / 2;
    for (i, width) in widths.into_iter().enumerate() {
        if i % 2 == 0 {
            for y in H / 3..H * 2 / 3 {
                for p in frame[(y * W + x) * 4..(y * W + x + unit * width) * 4]
                    .as_chunks_mut::<4>()
                    .0
                {
                    p.copy_from_slice(&[0, 0, 0, 255]);
                }
            }
        }
        x += unit * width;
    }
    frame
}

pub(super) fn qr_fixture() -> Vec<u8> {
    // Version 1-L byte-mode "SILEX", low bit is the leftmost module.
    let rows: [u32; 21] = [
        0x1fda7f, 0x104e41, 0x175b5d, 0x174a5d, 0x17545d, 0x105041, 0x1fd57f, 0x001b00, 0x046ff7,
        0x0e41a0, 0x1f14c3, 0x10472d, 0x15504f, 0x04af00, 0x1ce97f, 0x01bd41, 0x1ce95d, 0x08c45d,
        0x17175d, 0x08c141, 0x1e537f,
    ];
    let mut frame = vec![255; W * H * 4];
    for y in 0..210 {
        for x in 0..210 {
            if rows[y / 10] & (1 << (x / 10)) != 0 {
                let start = ((y + 100) * W + x + 100) * 4;
                frame[start..start + 3].fill(0);
            }
        }
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_ean_and_broken_frames() {
        let hit = detect(&fixture()).unwrap();
        assert_eq!(hit.payload, "9780201616224");
        assert_eq!(hit.kind, "EAN-13");
        assert!(hit.url().is_none());
        assert!(detect(&[0; 12]).is_none());
        assert!(detect(&vec![255; W * H * 4]).is_none());
    }
    #[test]
    fn preview_coordinates_and_web_urls() {
        let mut hit = Hit {
            kind: "QR",
            payload: "https://example.org".into(),
            bounds: [0.125, 0.125, 0.5, 0.75],
        };
        assert_eq!(hit.corners(true), [0.5, 0.125, 0.875, 0.75]);
        assert_eq!(hit.corners(false), hit.bounds);
        assert!(hit.url().is_some());
        for payload in [
            "file:///tmp/fixture",
            "https://name@example.org",
            "javascript:alert(1)",
            "text",
        ] {
            hit.payload = payload.into();
            assert!(hit.url().is_none());
        }
    }

    #[test]
    fn qr_decodes_without_hardware() {
        let frame = qr_fixture();
        let hit = detect(&frame).unwrap();
        assert_eq!(hit.kind, "QR");
        assert_eq!(hit.payload, "SILEX");
        assert!(hit.bounds[2] > hit.bounds[0] && hit.bounds[3] > hit.bounds[1]);
    }
}
