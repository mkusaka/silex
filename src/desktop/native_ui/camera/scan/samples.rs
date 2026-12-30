//! Independent samples from Zint 2.15 --dump. Modules are packed MSB first.
use super::{H, W};
pub(in super::super) const SAMPLES: &[(&str, &str, &str)] = &[
    ("EAN-8", "96385074", "A2D7BD6EA9DCA25CA"),
    ("UPC-E", "04252614", "A749B936BCCAA"),
    ("CODE-39", "SILEX-42", "96D5ACAD356A6D654B5A56D4D6B2B4B68"),
    ("CODE-128", "SILEX-42", "D21BA31146E8D1C5A6E5DEB718BB1D6"),
    (
        "PDF417",
        "SILEX-42",
        "FF547D5F3518173EEF5787F452\nFF547D4624F9984F6F5207F452\nFF54757E2123D44F0D47C7F452\nFF546BCFBA239E53CAF3C7F452\nFF546B8437E9DE094F5CE7F452\nFF547AF43CBC5FA76F5E17F452\nFF5474EFB9C51CCCED3BC7F452",
    ),
    (
        "DATA-MATRIX",
        "SILEX-42",
        "AAA8\nA364\n9400\nA5A4\n8C18\nAFBC\nAF08\nABAC\n9F08\nD914\nE5B8\nE7DC\nCB88\nFFFC",
    ),
    (
        "AZTEC",
        "SILEX-42",
        "01D2\n9FA8\nB068\n3FFC\nB01A\nB7D6\n745C\n9552\n9454\n77DC\nB018\nDFFA\n0C66\n0EAE\n934A",
    ),
];

pub(in super::super) fn render(kind: &str, modules: &str) -> Vec<u8> {
    let rows = modules.lines().count();
    let width = modules.lines().next().unwrap().len() * 4;
    let (dx, dy) = match (kind, rows) {
        (_, 1) => (4, 140),
        ("PDF417", _) => (4, 12),
        _ => (12, 12),
    };
    let top = (H - rows * dy) / 2;
    let left = (W - width * dx) / 2;
    let mut rgba = vec![255; W * H * 4];
    for (y, row) in modules.lines().enumerate() {
        for (i, c) in row.chars().enumerate() {
            let bits = c.to_digit(16).unwrap();
            for bit in 0..4 {
                if bits & (8 >> bit) == 0 {
                    continue;
                }
                let x = left + (i * 4 + bit) * dx;
                for yy in top + y * dy..top + (y + 1) * dy {
                    let start = (yy * W + x) * 4;
                    for pixel in rgba[start..start + dx * 4].as_chunks_mut::<4>().0 {
                        pixel[..3].fill(0);
                    }
                }
            }
        }
    }
    rgba
}
#[cfg(test)]
#[test]
fn independent_barcode_samples() {
    for &(kind, text, data) in SAMPLES {
        let hit = super::detect(&render(kind, data)).unwrap_or_else(|| panic!("missing {kind}"));
        assert_eq!((hit.kind, hit.payload.as_str()), (kind, text));
        let [l, t, r, b] = hit.bounds;
        assert!(
            l >= 0. && t >= 0. && r <= 1. && b <= 1. && r > l && b > t,
            "{kind} {hit:?}"
        );
    }
}

#[cfg(test)]
#[test]
fn vertical_bars_map_back_to_sensor_coordinates() {
    let &(kind, text, data) = SAMPLES.iter().find(|s| s.0 == "EAN-8").unwrap();
    let source = render(kind, data);
    let mut rotated = vec![255; W * H * 4];
    for y in 0..H {
        for x in 0..H {
            let src = (y * W + x + (W - H) / 2) * 4;
            let dst = (x * W + (H - 1 - y) + (W - H) / 2) * 4;
            rotated[dst..dst + 4].copy_from_slice(&source[src..src + 4]);
        }
    }
    let hit = super::detect(&rotated).unwrap();
    assert_eq!((hit.kind, hit.payload.as_str()), (kind, text));
    let [l, t, r, b] = hit.bounds;
    assert!(l < 0.5 && r > 0.5 && t < 0.3 && b > 0.7);
}
