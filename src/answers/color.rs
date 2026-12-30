//! sRGB parsing and contrast. OKLab transformation constants by Björn Ottosson.
type Color = [u8; 4];
fn channel(x: f64) -> u8 {
    (x * 255. + 1e-12).round() as u8
}
fn oklch(light: f64, chroma: f64, hue: f64) -> [u8; 3] {
    if light == 0.0 {
        return [0; 3];
    }
    if light == 1.0 {
        return [255; 3];
    }
    let (sin, cos) = hue.to_radians().sin_cos();
    let rgb = |c: f64| {
        let a = c * cos;
        let b = c * sin;
        let l = (light + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let m = (light - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let s = (light - 0.0894841775 * a - 1.291485548 * b).powi(3);
        [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
        ]
    };
    let in_gamut = |c| rgb(c).iter().all(|x| (0.0..=1.0).contains(x));
    let (mut lo, mut hi) = (0., chroma);
    if in_gamut(chroma) {
        lo = chroma
    } else {
        for _ in 0..14 {
            let mid = (lo + hi) / 2.;
            if in_gamut(mid) { lo = mid } else { hi = mid }
        }
    }
    rgb(lo).map(|c| {
        channel(if c <= 0.0031308 {
            12.92 * c
        } else {
            1.055 * c.powf(1. / 2.4) - 0.055
        })
    })
}
fn numeric(s: &str) -> Option<f64> {
    if s.contains(['e', 'E']) {
        return None;
    }
    s.parse::<f64>().ok().filter(|x| x.is_finite())
}
fn scaled(s: &str, max: f64) -> Option<f64> {
    let x = if let Some(p) = s.strip_suffix('%') {
        numeric(p)? / 100.
    } else {
        numeric(s)? / max
    };
    (0.0..=1.0).contains(&x).then_some(x)
}
fn functional(name: &str, args: &str) -> Option<Color> {
    let (mut parts, mut alpha): (Vec<_>, _) = if args.contains(',') {
        (args.split(',').map(str::trim).collect(), None)
    } else {
        let (values, a) = args
            .split_once('/')
            .map_or((args, None), |(v, a)| (v, Some(a.trim())));
        (values.split_ascii_whitespace().collect(), a)
    };
    if parts.len() == 4 && args.contains(',') {
        alpha = parts.pop()
    }
    let &[a, b, c] = parts.as_slice() else {
        return None;
    };
    let [r, g, b] = match name {
        "rgb" | "rgba" => [
            channel(scaled(a, 255.)?),
            channel(scaled(b, 255.)?),
            channel(scaled(c, 255.)?),
        ],
        "hsl" | "hsla" => {
            let h = numeric(a)?.rem_euclid(360.) / 30.;
            let sat = scaled(b, 100.)?;
            let light = scaled(c, 100.)?;
            let amplitude = sat * light.min(1. - light);
            [0., 8., 4.].map(|n| {
                let k = (n + h) % 12.;
                channel(light - amplitude * (k - 3.).min(9. - k).clamp(-1., 1.))
            })
        }
        "oklch" => {
            let l = scaled(a, 1.)?;
            let chroma = if let Some(p) = b.strip_suffix('%') {
                numeric(p)? * 0.004
            } else {
                numeric(b)?
            };
            if !(0.0..=1.).contains(&chroma) {
                return None;
            }
            oklch(l, chroma, numeric(c)?.rem_euclid(360.))
        }
        _ => return None,
    };
    Some([r, g, b, channel(scaled(alpha.unwrap_or("1"), 1.)?)])
}
fn parse(text: &str) -> Option<Color> {
    let s = text.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if !matches!(hex.len(), 3 | 4 | 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let width = if hex.len() < 5 { 1 } else { 2 };
        let mut color = [255; 4];
        for (index, start) in (0..hex.len()).step_by(width).enumerate() {
            color[index] = u8::from_str_radix(&hex[start..start + width], 16).ok()?
                * if width == 1 { 17 } else { 1 };
        }
        return Some(color);
    }
    if let Some((name, body)) = s.split_once('(') {
        return functional(name, body.strip_suffix(')')?);
    }
    Some(match s {
        "red" => [255, 0, 0, 255],
        "coral" => [255, 127, 80, 255],
        "tomato" => [255, 99, 71, 255],
        "crimson" => [220, 20, 60, 255],
        "orange" => [255, 165, 0, 255],
        "gold" => [255, 215, 0, 255],
        "yellow" => [255, 255, 0, 255],
        "lime" => [0, 255, 0, 255],
        "green" => [0, 128, 0, 255],
        "teal" => [0, 128, 128, 255],
        "cyan" | "aqua" => [0, 255, 255, 255],
        "skyblue" => [135, 206, 235, 255],
        "dodgerblue" => [30, 144, 255, 255],
        "blue" => [0, 0, 255, 255],
        "indigo" => [75, 0, 130, 255],
        "rebeccapurple" => [102, 51, 153, 255],
        "purple" => [128, 0, 128, 255],
        "violet" => [238, 130, 238, 255],
        "magenta" | "fuchsia" => [255, 0, 255, 255],
        "pink" => [255, 192, 203, 255],
        "hotpink" => [255, 105, 180, 255],
        "salmon" => [250, 128, 114, 255],
        "brown" => [165, 42, 42, 255],
        "tan" => [210, 180, 140, 255],
        "beige" => [245, 245, 220, 255],
        "ivory" => [255, 255, 240, 255],
        "white" => [255, 255, 255, 255],
        "silver" => [192, 192, 192, 255],
        "gray" | "grey" => [128, 128, 128, 255],
        "slategray" | "slategrey" => [112, 128, 144, 255],
        "darkgray" | "darkgrey" => [169, 169, 169, 255],
        "charcoal" => [54, 69, 79, 255],
        "black" => [0, 0, 0, 255],
        "navy" => [0, 0, 128, 255],
        "olive" => [128, 128, 0, 255],
        "maroon" => [128, 0, 0, 255],
        "turquoise" => [64, 224, 208, 255],
        "lavender" => [230, 230, 250, 255],
        _ => return None,
    })
}
fn composite(fg: Color, bg: Color) -> Color {
    let a = fg[3] as f64 / 255.;
    std::array::from_fn(|i| {
        if i == 3 {
            255
        } else {
            (fg[i] as f64 * a + bg[i] as f64 * (1. - a)).round() as u8
        }
    })
}
fn linear(v: u8) -> f64 {
    let x = v as f64 / 255.;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
fn luminance(color: Color) -> f64 {
    let [r, g, b, _] = color.map(linear);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
pub(super) fn color(q: &str) -> Option<String> {
    if !(3..=160).contains(&q.len()) {
        return None;
    }
    let q = q.trim().to_ascii_lowercase();
    if let Some((fg, bg)) = q.split_once(" on ").or_else(|| q.split_once(" vs ")) {
        let background = composite(parse(bg)?, [255; 4]);
        let a = luminance(composite(parse(fg)?, background));
        let b = luminance(background);
        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        let grade = if ratio >= 7. {
            "AAA"
        } else if ratio >= 4.5 {
            "AA"
        } else if ratio >= 3. {
            "AA Large"
        } else {
            "Fail"
        };
        let value = super::calc::decimal((ratio * 100.).floor() / 100., 2);
        return Some(format!("{value}:1 ({grade})"));
    }
    Some(hex(parse(&q)?))
}
#[cfg(test)]
#[test]
fn vectors() {
    for line in include_str!("colors.tsv").lines() {
        let (q, expected) = line.split_once('\t').unwrap();
        assert_eq!(color(q).as_deref().unwrap_or("-"), expected, "{q}");
    }
}

fn hex([r, g, b, a]: Color) -> String {
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}
fn hsl([r, g, b, _]: Color) -> String {
    let [r, g, b] = [r, g, b].map(|x| f64::from(x) / 255.);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let light = (max + min) / 2.;
    let (hue, sat) = if delta == 0. {
        (0., 0.)
    } else {
        let h = if max == r {
            (g - b) / delta
        } else if max == g {
            (b - r) / delta + 2.
        } else {
            (r - g) / delta + 4.
        };
        (
            h.rem_euclid(6.) * 60.,
            delta / (1. - (2. * light - 1.).abs()),
        )
    };
    format!(
        "{}, {}%, {}%",
        hue.round() % 360.,
        (sat * 100.).round(),
        (light * 100.).round()
    )
}
fn oklch_text([r, g, b, _]: Color) -> String {
    use super::calc::decimal;
    let [r, g, b] = [r, g, b].map(linear);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let light = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
    let b = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    let c = a.hypot(b);
    let h = if c < 0.00005 {
        0.
    } else {
        b.atan2(a).to_degrees().rem_euclid(360.)
    };
    let hue = decimal(h, 2);
    format!(
        "{}% {} {}",
        decimal(light * 100., 2),
        decimal(c, 4),
        if hue == "360" { "0" } else { &hue }
    )
}
pub(super) fn row(q: &str) -> Option<super::Row> {
    let copy = color(q)?;
    let query = q.to_ascii_lowercase();
    if let Some((fg, bg)) = query
        .split_once(" on ")
        .or_else(|| query.split_once(" vs "))
    {
        let title = copy.replace(" (", "  ·  ").trim_end_matches(')').to_owned();
        return Some((
            "color",
            title,
            format!("{} on {}", hex(parse(fg)?), hex(parse(bg)?)),
            copy,
        ));
    }
    let c = parse(&copy)?;
    let [r, g, b, a] = c;
    let hsl = hsl(c);
    let oklch = oklch_text(c);
    let subtitle = if a == 255 {
        format!("rgb({r}, {g}, {b})  ·  hsl({hsl})  ·  oklch({oklch})")
    } else {
        let f = f64::from(a) / 255.;
        let alpha = super::calc::decimal(
            f,
            if channel((f * 100.).round() / 100.) == a {
                2
            } else {
                3
            },
        );
        format!(
            "rgba({r}, {g}, {b}, {alpha})  ·  hsla({hsl}, {alpha})  ·  oklch({oklch} / {alpha})"
        )
    };
    Some(("color", copy.clone(), subtitle, copy))
}

pub(super) fn inspect(query: &str) -> Option<Vec<(String, String)>> {
    let q = query.to_ascii_lowercase();
    let pair = q.split_once(" on ").or_else(|| q.split_once(" vs "));
    let fg = pair.map_or(q.as_str(), |(s, _)| s);
    let (_, hex, notation, _) = row(fg)?;
    let mut fields = vec![("HEX".into(), hex.clone())];
    fields.extend(
        ["RGB", "HSL", "OKLCH"]
            .into_iter()
            .zip(notation.split("  ·  "))
            .map(|(k, v)| (k.into(), v.into())),
    );
    if pair.is_some() {
        fields.push(("Pair Ratio".into(), color(&q)?));
    }
    for (label, bg) in [("vs Dark", "#0F1216"), ("vs Light", "#FFFFFF")] {
        fields.push((label.into(), color(&format!("{hex} on {bg}"))?));
    }
    Some(fields)
}
