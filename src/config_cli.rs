//! Check the plain configuration CLI before loading a catalog or writing a file.
pub const USAGE: &str = "usage: switchblade [ctl] config <list [--json] | get <key> [--json] | set <key> <value> | reset <key | --all>>";

pub fn parse(args: &mut [String]) -> Result<(), String> {
    match args {
        [] => Ok(()),
        [op] if op == "list" => Ok(()),
        [op, flag] if op == "list" && flag == "--json" => Ok(()),
        [op, key] if op == "reset" && key == "--all" => Ok(()),
        [op, key] if matches!(op.as_str(), "reset" | "get") && !key.starts_with('-') => Ok(()),
        [op, key, _] if op == "set" && !key.starts_with('-') => Ok(()),
        [op, key, flag] if op == "get" && !key.starts_with('-') && flag == "--json" => Ok(()),
        [op, flag, key] if op == "get" && flag == "--json" && !key.starts_with('-') => {
            std::mem::swap(key, flag);
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
