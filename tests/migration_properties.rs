//! Import equivalent synthetic collections through different source formats.
use serde_json::{Value, json};
use silex::{migration, productivity};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Profile(PathBuf);
impl Profile {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("silex-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Profile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn import(path: &Path, config: &Path, flag: &str) -> Value {
    let args = [path.to_str().unwrap().to_owned(), flag.to_owned()];
    serde_json::from_str(&migration::cli(&args, config).unwrap()).unwrap()
}

#[test]
fn equivalent_json_and_plist_preserve_special_characters() {
    let profile = Profile::new("equivalent");
    let json_path = profile.0.join("export.json");
    let xml_path = profile.0.join("export.plist");
    let mut xml = String::from("<plist><array>");
    let mut rows = Vec::new();
    let mut expected = Vec::new();
    let tokens = [
        "&", "<", ">", "'", "\"", "\\", "\\n", "\n", "\r\n", "\t", "雪", "🙃",
    ];
    for a in tokens {
        for b in tokens {
            let key = format!(";e{}", rows.len());
            let body = format!("text {a}{b}");
            let encoded: String = body
                .chars()
                .map(|c| format!("&#x{:X};", c as u32))
                .collect();
            xml.push_str(&format!("<dict><key>replace</key><string>{key}</string><key>with</key><string>{encoded}</string></dict>"));
            rows.push(json!({"keyword":key,"text":body}));
            expected.push((key.clone(), key, body));
        }
    }
    xml.push_str("</array></plist>");
    fs::write(&xml_path, xml).unwrap();
    fs::write(&json_path, json!({"snippets":rows}).to_string()).unwrap();
    let config = profile.0.join("profile");
    let preview = import(&json_path, &config, "--dry-run");
    assert_eq!(preview, import(&xml_path, &config, "--dry-run"));
    assert!(!config.exists());
    let applied = import(&xml_path, &config, "--apply");
    assert_eq!(applied["accepted"], preview["accepted"]);
    assert_eq!(productivity::snippets(&config), expected);
    let file = config.join("snippets.tsv");
    let before = fs::read(&file).unwrap();
    assert_eq!(
        import(&json_path, &config, "--apply")["accepted"],
        json!([])
    );
    assert_eq!(before, fs::read(file).unwrap());
}

#[test]
fn collisions_use_first_valid_entry_per_collection_in_source_order() {
    let profile = Profile::new("conflicts");
    let path = profile.0.join("export.json");
    let mut rows = Vec::new();
    let mut accepted = Vec::new();
    for i in 0..32 {
        let key = format!("test{i}");
        let title = format!("Example {i}");
        let url = format!("https://example.org/{i}?q={{Query}}");
        rows.push(json!({"keyword":key,"name":title,"url":url,"text":"ambiguous"}));
        for link in [false, true] {
            let field = if link { "url" } else { "text" };
            let value = if link { url.as_str() } else { "body" };
            accepted.push(rows.len() + 1);
            rows.push(json!({"keyword":key,"name":title,(field):value}));
            rows.push(
                json!({"keyword":key.to_uppercase(),"name":format!("Other {i}"),(field):value}),
            );
            rows.push(
                json!({"keyword":format!("other{i}"),"name":title.to_uppercase(),(field):value}),
            );
        }
    }
    for round in 0..2 {
        let config = profile.0.join(format!("config{round}"));
        fs::write(&path, json!(rows).to_string()).unwrap();
        let result = import(&path, &config, "--apply");
        let ids: Vec<_> = result["accepted"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["row"].as_u64().unwrap() as usize)
            .collect();
        assert_eq!(ids, accepted);
        assert_eq!(
            result["skipped"].as_array().unwrap().len() + ids.len(),
            rows.len()
        );
        assert_eq!(productivity::snippets(&config).len(), 32);
        let links = productivity::quicklinks(&config);
        assert_eq!(links.len(), productivity::builtins().len() + 32);
        assert!(
            links
                .iter()
                .filter(|(k, _, _)| k.starts_with("test"))
                .all(|(_, _, v)| v.ends_with("{query}"))
        );
        assert_eq!(import(&path, &config, "--apply")["accepted"], json!([]));
        rows.rotate_left(7);
    }
}
