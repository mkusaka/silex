//! Worker errors can contain module strings and local paths. Only fixed copy
//! crosses the worker channel. The guest's trap record stays private.
pub(super) struct Failure {
    pub title: &'static str,
    pub detail: &'static str,
}

impl Failure {
    pub const STOPPED: Self = Self {
        title: "Plugin stopped",
        detail: "The plugin could not finish the request.",
    };

    pub fn startup(error: &str, trapped: bool) -> Self {
        if trapped {
            return Self::STOPPED;
        }
        let detail = match error {
            "Argument too long." => "Shorten the command argument.",
            "Invalid command ID." => "Invalid command ID.",
            "Plugin or command is disabled." => "Plugin or command is disabled.",
            "Plugin is not installed." => "Plugin is not installed.",
            "Plugin directory unavailable." => "Plugin directory unavailable.",
            "Plugin installation changed during loading." => {
                "Plugin installation changed during loading."
            }
            "Root integration has not been approved for this build." => {
                "Root integration has not been approved for this build."
            }
            "Clipboard text unavailable or too long." => "Clipboard text unavailable or too long.",
            "unsupported plugin ABI" => "Unsupported plugin ABI.",
            _ => "Check the plugin installation and command settings.",
        };
        Self {
            title: "Couldn't load plugin",
            detail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trap_takes_precedence_and_never_displays_engine_text() {
        let error = Failure::startup("synthetic engine message", true);
        assert_eq!(error.title, "Plugin stopped");
        assert_eq!(error.detail, Failure::STOPPED.detail);
        assert!(!error.detail.contains("synthetic"));
    }

    #[test]
    fn only_exact_known_loading_errors_get_specific_hints() {
        let error = Failure::startup("Plugin is not installed.", false);
        assert_eq!(error.title, "Couldn't load plugin");
        assert_eq!(error.detail, "Plugin is not installed.");
        let other = Failure::startup("Plugin is not installed. synthetic extra detail", false);
        assert_eq!(
            other.detail,
            "Check the plugin installation and command settings."
        );
    }
}
