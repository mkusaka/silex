use super::{Device, Result, Value, address, array, battery, cmd, paired_json, read};
use std::process::Command;

fn native(action: &str, id: &str) -> Result<String> {
    let command = cmd(
        "/usr/bin/osascript",
        &["-l", "JavaScript", "-e", include_str!("bluetooth.js")],
    );
    let request = serde_json::json!({"action":action,"address":id}).to_string();
    crate::native::execute_bounded::<262144>(command, Some(request.as_bytes()), true, 12)
        .map_err(|_| "Bluetooth unavailable. Check permissions and refresh the device list.".into())
}

// Resolve only absolute paths. Use the same helper for inventory and mutation.
fn helper() -> Option<Command> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("blueutil"))
        .find(|path| path.is_file())
        .map(Command::new)
}
fn inventory(mut helper: Command) -> Result<Vec<Value>> {
    helper.args(["--paired", "--format", "json"]);
    array(&read(helper)?)
}

pub(super) fn discover(background: bool) -> Result<Vec<Device>> {
    if background {
        // Don't ask for access or do battery queries during launcher search.
        return Ok(paired_json(array(&native("background", "")?)?));
    }
    let rows = if let Some(helper) = helper() {
        inventory(helper)?
    } else {
        array(&native("list", "")?)?
    };
    let mut devices = paired_json(rows);
    if !devices.is_empty() {
        battery::enrich(&mut devices, read);
    }
    Ok(devices)
}

fn matches(device: &Device, rows: &[Value]) -> bool {
    let Some(key) = battery::identity(&device.id) else {
        return false;
    };
    let mut candidates = rows.iter().filter(|d| {
        d["address"]
            .as_str()
            .is_some_and(|id| address(id) && battery::identity(id) == Some(key))
    });
    let Some(row) = candidates.next() else {
        return false;
    };
    let state = &row["connected"];
    candidates.next().is_none() && (state == device.active || state == u8::from(device.active))
}

pub(super) fn switch(device: &Device) -> Result<String> {
    let operation = device.command("macos")?;
    if let Some(mut helper) = helper() {
        let rows = inventory(Command::new(helper.get_program()))?;
        if !matches(device, &rows) {
            return Err("Device changed. Refresh the Bluetooth list.".into());
        }
        helper.args(operation.get_args());
        return super::apply(helper);
    }
    let action = if device.active {
        "disconnect"
    } else {
        "connect"
    };
    if native(action, &device.id)?.trim() != r#""ok""# {
        return Err("Bluetooth request failed".into());
    }
    Ok("Request sent".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helper_requires_unique_address_and_unchanged_state() {
        let rows = array(r#"[{"address":"11-22-33-44-AA-BB","connected":0}]"#).unwrap();
        let mut device = paired_json(rows.clone()).pop().unwrap();
        device.id = "11:22:33:44:aa:bb".into();
        assert!(matches(&device, &rows));
        assert!(!matches(&device, &[]));
        assert!(!matches(&device, &[rows[0].clone(), rows[0].clone()]));
        device.active = true;
        assert!(!matches(&device, &rows));
        let mut row = rows[0].clone();
        row["connected"] = Value::Null;
        assert!(!matches(&device, &[row.clone()]));
        row["connected"] = true.into();
        assert!(matches(&device, &[row.clone()]));
        row["address"] = "AA:BB:CC:DD:EE:FF".into();
        assert!(!matches(&device, &[row]));
    }
}
