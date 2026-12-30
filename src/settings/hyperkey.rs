//! Reversible plans for macOS HID usage mappings. No device access.
use std::fmt::Write;

const F18: u64 = 0x0007_0000_006D;
const SRC: &str = "HIDKeyboardModifierMappingSrc";
const DST: &str = "HIDKeyboardModifierMappingDst";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum Key {
    CapsLock = 0x0007_0000_0039,
    RightCommand = 0x0007_0000_00E7,
    RightOption = 0x0007_0000_00E6,
}
impl Key {
    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "caps" => Some(Self::CapsLock),
            "rcmd" => Some(Self::RightCommand),
            "ropt" => Some(Self::RightOption),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Baseline {
    /// A service already replayed pending undo. All entries belong to the user.
    Verified,
    /// Legacy snapshots can contain obsolete launcher mappings.
    Legacy,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub apply: String,
    pub restore: String,
}

fn usage(block: &str, name: &str) -> Option<u64> {
    let after = block
        .split_once(name)?
        .1
        .trim_start_matches('"')
        .trim_start();
    let raw = after
        .strip_prefix([':', '='])?
        .trim_start()
        .trim_start_matches('"');
    let token = raw.split(['"', ',', ';', ' ', '\n', '\t', '\r']).next()?;
    if let Some(hex) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).ok()
    } else {
        token.parse().ok()
    }
}

fn encode(rows: &[(u64, u64)]) -> Result<String, &'static str> {
    let mut text = String::from("{\"UserKeyMapping\":[");
    for (i, (src, dst)) in rows.iter().enumerate() {
        if i > 0 {
            text.push(',');
        }
        write!(text, "{{\"{SRC}\":0x{src:X},\"{DST}\":0x{dst:X}}}").unwrap();
    }
    text.push_str("]}");
    if text.len() > 4096 {
        Err("mapping exceeds device document limit")
    } else {
        Ok(text)
    }
}

/// Build both documents before applying either one. Reject partial pairs so
/// that an incomplete read cannot silently drop somebody else's remap.
pub fn plan(key: Key, current: &str, source: Baseline) -> Result<Plan, &'static str> {
    let input = current.trim();
    if input.len() > 65536 {
        return Err("mapping input too large");
    }
    let mut rows = Vec::new();
    let mut pairs = 0;
    for block in input.split('{').skip(1) {
        if !block.contains(SRC) && !block.contains(DST) {
            continue;
        }
        let (block, _) = block.split_once('}').ok_or("incomplete mapping")?;
        let src = usage(block, SRC).ok_or("invalid mapping source")?;
        let dst = usage(block, DST).ok_or("invalid mapping destination")?;
        pairs += 1;
        if source == Baseline::Legacy
            && dst == F18
            && [Key::CapsLock, Key::RightCommand, Key::RightOption]
                .iter()
                .any(|k| *k as u64 == src)
        {
            continue;
        }
        rows.push((src, dst));
    }
    if pairs != input.matches(SRC).count()
        || pairs != input.matches(DST).count()
        || (pairs == 0 && !matches!(input, "(null)" | "()" | "[]" | "{\"UserKeyMapping\":[]}"))
    {
        return Err("unrecognized mapping snapshot");
    }
    let restore = encode(&rows)?;
    rows.retain(|&(src, _)| src != key as u64);
    rows.push((key as u64, F18));
    Ok(Plan {
        apply: encode(&rows)?,
        restore,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verified_and_legacy_preserve_foreign_mappings_in_order() {
        let raw = format!(
            "( {{ {DST} = 30064771181; {SRC} = 30064771129; }}, {{ {SRC}=2; {DST}=3; }}, {{ {SRC}=0x7000000E7; {DST}=9; }} )"
        );
        let verified = plan(Key::RightCommand, &raw, Baseline::Verified).unwrap();
        let caps = Key::CapsLock as u64;
        let cmd = Key::RightCommand as u64;
        assert_eq!(
            verified.restore,
            encode(&[(caps, F18), (2, 3), (cmd, 9)]).unwrap()
        );
        assert_eq!(
            verified.apply,
            encode(&[(caps, F18), (2, 3), (cmd, F18)]).unwrap()
        );
        let legacy = plan(Key::RightCommand, &verified.restore, Baseline::Legacy).unwrap();
        assert_eq!(legacy.restore, encode(&[(2, 3), (cmd, 9)]).unwrap());
        assert_eq!(legacy.apply, encode(&[(2, 3), (cmd, F18)]).unwrap());
    }
    #[test]
    fn reversible_across_every_source_and_destination() {
        for slug in ["caps", "rcmd", "ropt"] {
            let key = Key::from_slug(slug).unwrap();
            for src in 0..=255 {
                let doc = encode(&[(0x700000000 + src, F18), (42, 7)]).unwrap();
                let p = plan(key, &doc, Baseline::Verified).unwrap();
                assert_eq!(p.restore, doc);
                assert_eq!(
                    plan(key, &p.apply, Baseline::Verified).unwrap().apply,
                    p.apply
                );
            }
        }
    }
    #[test]
    fn malformed_or_oversize_input_has_no_plan() {
        assert!(plan(Key::CapsLock, "(null)", Baseline::Verified).is_ok());
        for bad in [
            "",
            "error",
            "{HIDKeyboardModifierMappingSrc=42;}",
            "{HIDKeyboardModifierMappingSrc=9;HIDKeyboardModifierMappingDst=0x;}",
        ] {
            assert!(plan(Key::CapsLock, bad, Baseline::Verified).is_err());
        }
        assert!(
            plan(
                Key::CapsLock,
                &format!("{{{SRC}=1;{DST}=2;}}").repeat(60),
                Baseline::Verified
            )
            .is_err()
        );
    }
}
