//! Supported glass fill channels and saved Switchblade glass slot files.
use std::path::{Path, PathBuf};

pub fn preset(value: &str) -> Option<&'static str> {
    Some(match value.trim().to_ascii_lowercase().as_str() {
        "1" | "dusk" | "smoked" | "soft" => "dusk",
        "2" | "obsidian" => "obsidian",
        "3" | "carbon" | "matte" => "carbon",
        "4" | "custom1" => "custom1",
        "5" | "custom2" => "custom2",
        "6" | "custom3" => "custom3",
        "7" | "custom4" => "custom4",
        "8" | "custom5" => "custom5",
        "9" | "custom6" => "custom6",
        "10" | "mist" | "airy" => "mist",
        "11" | "solid" | "opaque" | "void" | "oled" => "solid",
        _ => return None,
    })
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fill {
    pub tint: [u8; 3],
    pub alpha: u8,
}
impl Fill {
    pub fn decode(raw: &str) -> Option<Self> {
        if raw.len() > 16384 {
            return None;
        }
        let mut tint = [None; 3];
        let mut alpha = None;
        for line in raw.lines().filter(|s| !s.is_empty() && !s.starts_with('#')) {
            let (key, v) = line.split_once('\t')?;
            if v.contains(char::is_control) {
                return None;
            }
            match key {
                "fill_r" => tint[0] = Some(v.parse().ok()?),
                "fill_g" => tint[1] = Some(v.parse().ok()?),
                "fill_b" => tint[2] = Some(v.parse().ok()?),
                "fill_alpha" => {
                    let value = v.parse::<f64>().ok()?;
                    if !(0.0..=1.0).contains(&value) {
                        return None;
                    }
                    alpha = Some((255. * value).round() as u8);
                }
                _ => {}
            }
        }
        Some(Self {
            tint: [tint[0]?, tint[1]?, tint[2]?],
            alpha: alpha?,
        })
    }
    fn path(home: &Path, slot: u8) -> Option<PathBuf> {
        (1..=6)
            .contains(&slot)
            .then(|| home.join("config").join(format!("glass-custom-{slot}.tsv")))
    }
    pub fn load(home: &Path, slot: u8) -> Option<Self> {
        let path = Self::path(home, slot)?;
        Self::read(&path)
    }
    pub fn active(home: &Path) -> Option<Self> {
        Self::read(&home.join("config/glass.tsv"))
    }
    fn read(path: &Path) -> Option<Self> {
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 16384 {
            return None;
        }
        Self::decode(&std::fs::read_to_string(path).ok()?)
    }
    pub fn save(&self, home: &Path, slot: u8) -> Result<(), String> {
        let path = Self::path(home, slot).ok_or("Invalid slot")?;
        if let Ok(meta) = path.symlink_metadata()
            && (!meta.is_file() || meta.len() > 16384)
        {
            return Err("Invalid existing slot".into());
        }
        super::edit(&path, |old| {
            if !old.is_empty() && Self::decode(old).is_none() {
                return Err("Invalid existing slot".into());
            }
            let [r, g, b] = self.tint;
            let mut body = format!(
                "preset\t{}\nfill_alpha\t{:.6}\nfill_r\t{r}\nfill_g\t{g}\nfill_b\t{b}\n",
                slot + 3,
                f64::from(self.alpha) / 255.
            );
            for line in old.lines() {
                if !matches!(
                    line.split('\t').next(),
                    Some("preset" | "fill_alpha" | "fill_r" | "fill_g" | "fill_b")
                ) {
                    body.push_str(line);
                    body.push('\n');
                }
            }
            if body.len() > 16384 {
                return Err("Slot too large".into());
            }
            Ok(body)
        })
        .map(|_| ())
        .map_err(|_| "Could not save this glass slot".into())
    }
}
#[test]
fn custom_slots_preserve_unsupported_fields_and_reject_corrupt_data() {
    let root = std::env::temp_dir().join(format!("silex-fill-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let fill = Fill {
        tint: [15, 25, 42],
        alpha: 193,
    };
    for i in 1..=6 {
        fill.save(&root, i).unwrap();
        assert_eq!(Fill::load(&root, i), Some(fill));
        assert_eq!(
            preset(&(i + 3).to_string()),
            Some(format!("custom{i}").as_str())
        );
    }
    assert!(fill.save(&root, 7).is_err());
    let path = Fill::path(&root, 1).unwrap();
    let mut prior = std::fs::read_to_string(&path).unwrap();
    prior.push_str("native_tint\t0.12\n");
    std::fs::write(&path, prior).unwrap();
    fill.save(&root, 1).unwrap();
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("native_tint\t0.12")
    );
    std::fs::write(&path, "broken").unwrap();
    assert!(fill.save(&root, 1).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "broken");
    std::fs::remove_dir_all(root).unwrap();
}
