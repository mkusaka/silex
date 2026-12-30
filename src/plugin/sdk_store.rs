//! Exercise a compiled Rust guest against real per-installation grants.
use super::{Session, install};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Home(PathBuf);
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "requires the compiled store SDK example"]
fn sdk_store_round_trip() {
    const COMMAND: &str = "ext:rust-store/remember";
    let module = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("sdk/target/wasm32-unknown-unknown/release/examples/store.wasm");
    let root = std::env::temp_dir().join(format!("silex-sdk-store-{}", getrandom::u64().unwrap()));
    fs::create_dir(&root).unwrap();
    let home = Home(root);
    let source = home.0.join("fixture");
    fs::create_dir(&source).unwrap();
    fs::write(
        source.join("switchblade.toml"),
        include_str!("../../sdk/store/switchblade.toml"),
    )
    .unwrap();
    fs::copy(module, source.join("plugin.wasm")).unwrap();
    install(&home.0, &source).unwrap();

    let prepared = Session::prepare(&home.0, COMMAND).unwrap();
    let grant = prepared.storage().unwrap();
    let path = home.0.join("data/plugin-rust-store.kv");
    let launch = |expected: &str| {
        let (_session, view) = Session::open(&home.0, COMMAND).unwrap();
        let previews = view["previews"].as_array().unwrap();
        assert_eq!(previews.len(), 1);
        assert_eq!(previews[0]["kind"], "toast");
        assert_eq!(previews[0]["text"], expected);
    };
    assert!(!grant.allowed());
    assert!(grant.reset().is_err());
    launch("Storage unavailable");
    assert!(!path.exists());

    grant.set(true).unwrap();
    launch("Storage saved");
    let saved = fs::read(&path).unwrap();
    assert!(!saved.is_empty());
    launch("Storage restored");
    assert_eq!(fs::read(&path).unwrap(), saved);

    grant.set(false).unwrap();
    launch("Storage unavailable");
    assert_eq!(fs::read(&path).unwrap(), saved);
    grant.set(true).unwrap();
    launch("Storage restored");
    assert_eq!(fs::read(&path).unwrap(), saved);
    grant.reset().unwrap();
    launch("Storage saved");
    launch("Storage restored");
}
