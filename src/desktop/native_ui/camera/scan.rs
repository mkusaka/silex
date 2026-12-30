//! Frame-local detection only. No decoded payload is used as a device argument.
use super::{H, W};
pub(super) mod samples;

use rxing::{BarcodeFormat as Format, DecodeHints, helpers::detect_in_luma_slice_with_hints};

const FORMATS: &[(Format, &str)] = &[
    (Format::EAN_13, "EAN-13"),
    (Format::EAN_8, "EAN-8"),
    (Format::UPC_E, "UPC-E"),
    (Format::CODE_39, "CODE-39"),
    (Format::CODE_128, "CODE-128"),
    (Format::PDF_417, "PDF417"),
    (Format::DATA_MATRIX, "DATA-MATRIX"),
    (Format::AZTEC, "AZTEC"),
];

#[derive(Debug, Clone)]
pub(super) struct Hit {
    pub kind: &'static str,
    pub payload: String,
    pub bounds: [f32; 4],
}
impl Hit {
    pub fn url(&self) -> Option<url::Url> {
        let text = self.payload.trim();
        let (scheme, rest) = text.split_once("://")?;
        if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
            || rest.starts_with('/')
            || text.contains('\\')
            || text.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return None;
        }
        let url = url::Url::parse(text).ok()?;
        (matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none())
        .then_some(url)
    }
    pub fn preview(&self, limit: usize) -> String {
        let mut text = self
            .payload
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if limit > 0 && text.len() > limit {
            text.truncate(text.floor_char_boundary(limit));
            text.push('…');
        }
        text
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
    let mut hints = DecodeHints {
        PossibleFormats: Some(FORMATS.iter().map(|(f, _)| *f).collect()),
        TryHarder: Some(false),
        ..Default::default()
    };
    let (result, vertical) =
        match detect_in_luma_slice_with_hints(&gray, W as u32, H as u32, None, &mut hints) {
            Ok(result) => (result, false),
            Err(_) => {
                // A full "try harder" read scans every row before attempting
                // rotation. Sample 15 evenly spaced columns instead.
                let mut columns = Vec::with_capacity(H * 15);
                for i in 1..=15 {
                    let x = W * i / 16;
                    columns.extend(gray[x..].iter().step_by(W).copied());
                }
                hints.PossibleFormats.as_mut()?.retain(|f| {
                    matches!(
                        f,
                        Format::EAN_8
                            | Format::EAN_13
                            | Format::UPC_E
                            | Format::CODE_39
                            | Format::CODE_128
                    )
                });
                (
                    detect_in_luma_slice_with_hints(&columns, H as u32, 15, None, &mut hints)
                        .ok()?,
                    true,
                )
            }
        };
    let &(_, kind) = FORMATS
        .iter()
        .find(|(f, _)| f == result.getBarcodeFormat())?;
    let payload = result.getText();
    if payload.trim().is_empty() || payload.len() > 4096 {
        return None;
    }
    let mut bounds = [1f32, 1., 0., 0.];
    for point in result.getPoints() {
        if !point.x.is_finite() || !point.y.is_finite() {
            continue;
        }
        let (x, y) = if vertical {
            ((point.y + 1.) / 16., point.x / H as f32)
        } else {
            (point.x / W as f32, point.y / H as f32)
        };
        let x = x.clamp(0., 1.);
        let y = y.clamp(0., 1.);
        bounds[0] = bounds[0].min(x);
        bounds[1] = bounds[1].min(y);
        bounds[2] = bounds[2].max(x);
        bounds[3] = bounds[3].max(y);
    }
    // Linear readers return the ends of a single scanline.
    if bounds[0] >= bounds[2] && bounds[1] >= bounds[3] {
        return None;
    }
    for axis in 0..2 {
        if bounds[axis] == bounds[axis + 2] {
            bounds[axis] = (bounds[axis] - 0.08).max(0.);
            bounds[axis + 2] = (bounds[axis + 2] + 0.08).min(1.);
        }
    }
    Some(Hit {
        kind,
        payload: payload.to_owned(),
        bounds,
    })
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
    // Version 3-L byte mode, encoded offline with libqrencode. The low bit
    // is the leftmost module. This fixture exercises URL action routing.
    let rows: [u32; 29] = [
        0x1fcef27f, 0x105efc41, 0x1749d75d, 0x1744ce5d, 0x174cc45d, 0x104aa241, 0x1fd5557f,
        0x16f700, 0x47badf7, 0x12512dad, 0x1d6003e6, 0x98a290b, 0x1a733170, 0x127539b7, 0x1b451e63,
        0xa77f511, 0x1ada4e64, 0x1663083e, 0x19a623f1, 0xbfe88b6, 0x1fb9341, 0x1d193d00,
        0x1b5a597f, 0xb177141, 0x1f64b5d, 0x1d91485d, 0x138a215d, 0x93e0f41, 0x19ba157f,
    ];
    let mut frame = vec![255; W * H * 4];
    const SIDE: usize = 29 * 9;
    for y in 0..SIDE {
        for x in 0..SIDE {
            if rows[y / 9] & (1 << (x / 9)) != 0 {
                let start = ((y + (H - SIDE) / 2) * W + x + (W - SIDE) / 2) * 4;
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
            "https:example.org",
            "https:///example.org",
            "https://exa\nmple.org",
            "https://example.org\\other",
        ] {
            hit.payload = payload.into();
            assert!(hit.url().is_none());
        }
    }

    #[test]
    fn preview_preserves_full_text_and_unicode() {
        let hit = Hit {
            kind: "QR",
            payload: " \nphoto\r\n\t日本語 ".into(),
            bounds: [0.; 4],
        };
        assert_eq!(hit.preview(0), "photo 日本語");
        assert_eq!(hit.preview(11), "photo 日…");
        assert_eq!(hit.payload, " \nphoto\r\n\t日本語 ");
    }
    #[test]
    fn qr_decodes_without_hardware() {
        let frame = qr_fixture();
        let hit = detect(&frame).unwrap();
        assert_eq!(hit.kind, "QR");
        assert_eq!(hit.payload, "https://github.com/anomalyco/switchblade");
        assert!(hit.url().is_some());
        assert!(hit.bounds[2] > hit.bounds[0] && hit.bounds[3] > hit.bounds[1]);
    }
}
