//! Compare indexed application search with the v0.1.3 explain stream on Linux.
#![cfg(target_os = "linux")]
use silex::search::rank;
use std::{fs, path::PathBuf, process::Command};

struct Catalog(PathBuf);
impl Drop for Catalog {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
#[ignore = "requires SILEX_REFERENCE on Linux"]
fn generated_catalog_order() {
    let reference = std::env::var_os("SILEX_REFERENCE").expect("pinned release");
    let root = Catalog(
        std::env::temp_dir().join(format!("silex-generated-{}", getrandom::u64().unwrap())),
    );
    let data = root.0.join("synthetic");
    let apps = data.join("applications");
    fs::create_dir_all(&apps).unwrap();
    let mut names = Vec::new();
    let mut queries = Vec::new();
    for stem in [
        "Asterwood",
        "Beaconhill",
        "Cobaltleaf",
        "Driftlake",
        "Elderstone",
        "Frosthill",
        "Goldenfern",
        "Hazelpath",
        "Indigomill",
        "Jasperpine",
        "Keystone",
        "Lindenwave",
        "Meadowvale",
        "Northlight",
        "Opalmist",
        "Prairiesun",
        "Quartzbay",
        "Rivermoon",
        "Silverwind",
        "Tidebrook",
        "Umberrose",
        "Violetpeak",
        "Willowfield",
        "Xenonstar",
        "Yellowmere",
        "Zephyrplain",
    ] {
        for candidate in [
            stem.into(),
            format!("{stem} Ed"),
            format!("{stem} Edit"),
            format!("{stem} Editor"),
            format!("{stem}Editor"),
            format!("My {stem} Editor"),
            format!("{stem} Studio Pro"),
            format!("{stem} Studio"),
            format!("{stem} Studio Cloud"),
            format!("The {stem} Suite"),
        ] {
            let i = names.len();
            fs::write(apps.join(format!("app{i:03}.desktop")),format!("[Desktop Entry]\nType=Application\nName={candidate}\nExec=true\nIcon=terminal\n")).unwrap();
            names.push(candidate);
        }
        queries.extend([
            stem.to_lowercase(),
            format!("{stem} edit"),
            format!("{stem}studio"),
            format!("{stem} suite"),
        ]);
    }
    let discovered = silex::platform::applications_in(vec![apps.clone(), apps])
        .into_iter()
        .map(|(title, _)| title)
        .collect::<Vec<_>>();
    assert_eq!(discovered.len(), names.len());
    let names = discovered;
    let mut checked = 0;
    for q in queries {
        let run = Command::new(&reference)
            .env("SWITCHBLADE_HOME", &root.0)
            .env("HOME", &root.0)
            .env("XDG_DATA_HOME", &data)
            .env("XDG_DATA_DIRS", &data)
            .args(["--demo", "--explain", &q])
            .output()
            .unwrap();
        assert!(run.status.success());
        let mut expected = vec![];
        for data in [&run.stdout, &run.stderr] {
            for line in String::from_utf8_lossy(data).lines() {
                if let Some((row, _)) = line.split_once(" Application ")
                    && let Some((_, title)) = row.trim().split_once(' ')
                    && let Some(i) = names.iter().position(|n| n == title.trim())
                {
                    expected.push(i);
                }
            }
        }
        assert!(!expected.is_empty(), "empty reference for {q}");
        let actual = rank(&q, &names);
        if actual != expected {
            println!("mismatch {q}: {actual:?} vs {expected:?}");
        } else {
            checked += 1;
        }
    }
    assert_eq!(checked, 104);
}
