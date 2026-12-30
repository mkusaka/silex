//! Only the installed application may request a change to its own login item.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Status {
    Off,
    On,
    Approval,
}

fn arguments(expected: Option<Status>) -> &'static [&'static str] {
    match expected {
        None => &["status"],
        Some(Status::Off) => &["enable", "off"],
        Some(Status::On) => &["disable", "on"],
        Some(Status::Approval) => &["disable", "approval"],
    }
}

fn response(expected: Option<Status>, output: &str) -> Result<Status, &'static str> {
    let status = match output.strip_suffix('\n').unwrap_or(output) {
        "off" => Status::Off,
        "on" => Status::On,
        "approval" => Status::Approval,
        _ => return Err("Could not read the macOS login item."),
    };
    if expected.is_some_and(|old| (old == Status::Off) == (status == Status::Off)) {
        return Err("Registration did not change. Refresh startup status or open Login Items.");
    }
    Ok(status)
}

#[cfg(target_os = "macos")]
pub(super) fn check(expected: Option<Status>) -> Result<Status, &'static str> {
    if cfg!(test) {
        return Err("Startup registration disabled during tests.");
    }
    let exe = std::env::current_exe().map_err(|_| "Cannot locate Silex.")?;
    let bundle = super::installed_bundle(&exe).ok_or("Install Silex.app in Applications first.")?;
    let output = silex::native::application::login_item(bundle, arguments(expected))?;
    response(expected, &output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_commands_bind_confirmation_to_the_observed_registration() {
        assert_eq!(arguments(None), ["status"]);
        for (old, name) in [
            (Status::Off, "off"),
            (Status::On, "on"),
            (Status::Approval, "approval"),
        ] {
            assert_eq!(response(None, name), Ok(old));
            assert_eq!(
                arguments(Some(old)),
                [
                    if old == Status::Off {
                        "enable"
                    } else {
                        "disable"
                    },
                    name
                ]
            );
            for new in ["on", "off", "approval"] {
                assert_eq!(
                    response(Some(old), new).is_ok(),
                    (old == Status::Off) != (new == "off")
                );
            }
        }
        assert_eq!(
            response(Some(Status::Off), "approval\n"),
            Ok(Status::Approval)
        );
        for extra in ["", "unknown", "off\non", "on\n\n", "false"] {
            assert!(response(None, extra).is_err());
        }
    }
}
