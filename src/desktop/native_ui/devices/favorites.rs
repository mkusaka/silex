//! Use the same stable command keys as root favorites. A renamed endpoint
//! may still have its old name in the profile, so unpin the stored key.
use super::{Device, Kind, Snapshot};

pub(super) fn toggle(
    data: &Snapshot,
    selected: &Device,
    pins: &[String],
) -> Option<(String, bool)> {
    if selected.kind == Kind::Bluetooth {
        return None;
    }
    let key = data
        .commands()
        .into_iter()
        .find(|row| row.device.same_endpoint(selected))?
        .key;
    let old = pins.iter().find(|id| **id == key).or_else(|| {
        pins.iter().find(|id| {
            id.starts_with("audio:")
                && data
                    .resolve_command(id)
                    .is_some_and(|row| row.device.same_endpoint(selected))
        })
    });
    Some(match old {
        Some(id) => (id.clone(), false),
        None => (key, true),
    })
}

fn next<'a>(data: &'a Snapshot, kind: Kind, pins: &[String]) -> Option<&'a Device> {
    let available: Vec<_> = pins
        .iter()
        .filter_map(|key| data.resolve_command(key))
        .filter(|row| row.device.kind == kind)
        .collect();
    let pool: Vec<_> = data
        .devices
        .iter()
        .filter(|d| available.iter().any(|row| row.device.same_endpoint(d)))
        .collect();
    if pool.is_empty() {
        return None;
    }
    let index = pool
        .iter()
        .position(|d| d.active)
        .map_or(0, |i| (i + 1) % pool.len());
    Some(pool[index])
}

pub(in super::super) fn cycle(key: &str, pins: &[String]) -> Result<String, String> {
    let (kind, title) = match key {
        "audio-next-input" => (Kind::Input, "Input"),
        "audio-next-output" => (Kind::Output, "Output"),
        _ => return Err("Unknown audio direction".into()),
    };
    let data = silex::native::devices::load("audio")?;
    let Some(target) = next(&data, kind, pins) else {
        return silex::native::run(key);
    };
    if target.active {
        return Ok(format!(
            "Already {}: {}",
            title.to_lowercase(),
            target.label
        ));
    }
    target.switch()?;
    Ok(format!("{title}: {}", target.label))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn favorites_cycle_in_device_order_per_direction() {
        let mut data = Snapshot::demo("audio");
        let cmds = data.commands();
        let pins = vec![
            cmds[3].key.clone(),
            cmds[1].key.clone(),
            cmds[4].key.clone(),
            "audio:out:unavailable".into(),
        ];
        let picked = |d: &Snapshot, kind| next(d, kind, &pins).map(|item| item.label.clone());
        assert_eq!(
            picked(&data, Kind::Output),
            Some(data.devices[1].label.clone())
        );
        assert_eq!(
            picked(&data, Kind::Input),
            Some(data.devices[4].label.clone())
        );
        data.devices[0].active = false;
        data.devices[1].active = true;
        assert_eq!(
            picked(&data, Kind::Output),
            Some(data.devices[3].label.clone())
        );
        data.devices[1].active = false;
        data.devices[3].active = true;
        assert_eq!(
            picked(&data, Kind::Output),
            Some(data.devices[1].label.clone())
        );
        assert!(next(&data, Kind::Output, &pins[2..]).is_none());
        assert_eq!(
            toggle(&data, &data.devices[3], &pins),
            Some((pins[0].clone(), false))
        );
        assert_eq!(
            toggle(&data, &data.devices[2], &pins),
            Some((cmds[2].key.clone(), true))
        );
        let bt = Snapshot::demo("bluetooth");
        assert!(toggle(&bt, &bt.devices[0], &pins).is_none());
    }
}
