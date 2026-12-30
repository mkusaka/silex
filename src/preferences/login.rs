//! Explicit sign-in actions. Reading an imported preference never enrolls an app.
use super::{Launcher, Preferences, egui, login_panel, open_login_panel};
use silex::settings;

#[cfg(any(target_os = "macos", test))]
mod macos;
#[cfg(any(windows, test))]
mod windows;
#[cfg(target_os = "macos")]
use macos::{Status, check};
#[cfg(windows)]
use windows::{Status, registry::check};

#[cfg(any(windows, target_os = "macos"))]
#[derive(Default)]
pub(super) struct Startup {
    status: Option<Result<Status, &'static str>>,
    reviewing: bool,
}

#[cfg(any(target_os = "macos", test))]
fn installed_bundle(executable: &std::path::Path) -> Option<&std::path::Path> {
    let bundle = executable.parent()?.parent()?.parent()?;
    let parent = bundle.parent()?;
    let managed = parent.file_name()? == "Silex" && parent.parent()?.file_name()? == "Applications";
    ((managed || parent.file_name()? == "Applications")
        && bundle.file_name()? == "Silex.app"
        && bundle.join("Contents/MacOS/silex") == executable)
        .then_some(bundle)
}

#[cfg(target_os = "macos")]
fn reveal_bundle() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|_| "Cannot locate Silex.")?;
    let bundle = installed_bundle(&exe).ok_or("Install Silex.app in Applications first.")?;
    let mut child = std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(bundle)
        .spawn()
        .map_err(|_| "Cannot reveal Silex in Finder.")?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn preference(app: &mut Launcher, desired: bool) -> Result<(), String> {
    if !app.demo {
        settings::registry::command(
            &app.home.join("config"),
            false,
            "set",
            &["launch_at_login".into(), desired.to_string()],
        )?;
    }
    app.options.insert("launch_at_login".into(), desired.into());
    Ok(())
}

impl Preferences {
    pub(super) fn login(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        let os = std::env::consts::OS;
        let Some((title, _, _)) = login_panel(os) else {
            ui.heading("Launch at Login");
            ui.label("Manage startup applications in your desktop environment.");
            return;
        };
        ui.heading(title);
        if app.demo {
            let mut desired = app
                .options
                .get("launch_at_login")
                .is_some_and(|v| v == true);
            if ui.checkbox(&mut desired, title).changed() {
                self.report(preference(app, desired), "Preview updated");
            }
            ui.weak("Demo · only this preview changes.");
            return;
        }
        #[cfg(any(windows, target_os = "macos"))]
        self.native_startup(ui, app);
        #[cfg(target_os = "macos")]
        if ui.button("Reveal Silex.app in Finder").clicked() {
            self.report(reveal_bundle(), "Requested Finder.");
        }
        let label = if os == "macos" {
            "Open Login Items"
        } else {
            "Open Startup Apps"
        };
        if ui.button(label).clicked() {
            self.report(open_login_panel(os, app.demo), "Requested system settings.");
        }
    }

    #[cfg(any(windows, target_os = "macos"))]
    pub(super) fn cancel_startup(&mut self) -> bool {
        let reviewing = self.startup.reviewing;
        self.startup = Startup::default();
        reviewing
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn native_startup(&mut self, ui: &mut egui::Ui, app: &mut Launcher) {
        if !ui.input(|input| input.focused) {
            self.startup.reviewing = false;
            return;
        }
        if ui.button("Refresh startup status").clicked() || self.startup.status.is_none() {
            self.startup.status = Some(check(None));
            self.startup.reviewing = false;
            ui.ctx().request_repaint();
        }
        let status = match self.startup.status {
            Some(Ok(status)) => status,
            Some(Err(error)) => {
                ui.label(error);
                return;
            }
            None => return,
        };
        #[cfg(target_os = "macos")]
        ui.label(match status {
            Status::Off => "Silex is not registered to open at login.",
            Status::On => "Silex is registered to open at login.",
            Status::Approval => "Allow Silex in Login Items to finish registration.",
        });
        #[cfg(windows)]
        ui.label(match status {
            Status::On => "This Silex installation is registered to start in the background at sign-in.",
            Status::Off => "Silex has no startup entry for this Windows account.",
            Status::DisabledByWindows => "Windows disabled this entry. Use Startup Apps to allow it again.",
            Status::OtherInstall => "An unmatched or incomplete Silex entry exists. This installation will leave it untouched.",
        });
        #[cfg(windows)]
        if status == Status::OtherInstall {
            return;
        }
        let enable = status == Status::Off;
        if !self.startup.reviewing {
            if ui
                .button(if enable {
                    "Start Silex at sign-in"
                } else {
                    "Remove startup entry"
                })
                .clicked()
            {
                self.startup.reviewing = true;
            }
            return;
        }
        ui.label(if enable {
            if cfg!(windows) {
                "Register this copy of Silex for your Windows account? Keep the executable in its current folder."
            } else {
                "Register this copy of Silex to open when you log in? macOS may require approval."
            }
        } else {
            "Remove this copy of Silex from startup for your account?"
        });
        // Do not let the original key press repeat into the confirmation.
        ui.input_mut(|input| {
            input.events.retain(|event| {
                !matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Enter | egui::Key::Space,
                        pressed: true,
                        repeat: true,
                        ..
                    }
                )
            });
        });
        if ui.button("Cancel").clicked() {
            self.startup.reviewing = false;
        } else if ui
            .button(if enable {
                "Confirm registration"
            } else {
                "Confirm removal"
            })
            .clicked()
        {
            self.startup.reviewing = false;
            let updated = check(Some(status));
            self.startup.status = Some(updated);
            match updated {
                Ok(_) => self.report(
                    preference(app, enable).map_err(|_| {
                        "Startup changed, but the profile preference could not be saved.".to_owned()
                    }),
                    "Startup registration updated.",
                ),
                Err(e) => self.report(Err(e.into()), ""),
            }
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn reveal_accepts_only_the_packaged_executable_in_applications() {
        let root = Path::new("/Applications/Silex.app");
        assert_eq!(
            installed_bundle(&root.join("Contents/MacOS/silex")),
            Some(root)
        );
        let managed = Path::new("/Applications/Silex/Silex.app");
        assert_eq!(
            installed_bundle(&managed.join("Contents/MacOS/silex")),
            Some(managed)
        );
        for path in [
            "/Applications/Other/Silex.app/Contents/MacOS/silex",
            "/Downloads/Silex/Silex.app/Contents/MacOS/silex",
            "/Downloads/Silex.app/Contents/MacOS/silex",
            "/Applications/Other.app/Contents/MacOS/silex",
            "/Applications/Silex.app/Contents/MacOS/tool",
            "/Applications/Silex.app/Contents/Resources/silex",
        ] {
            assert!(installed_bundle(Path::new(path)).is_none());
        }
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn leaving_or_backing_out_cancels_registration_review() {
        let mut prefs = Preferences {
            page: super::super::Page::Login,
            ..Default::default()
        };
        prefs.startup.reviewing = true;
        assert!(prefs.back());
        assert!(!prefs.startup.reviewing);
        prefs.page = super::super::Page::Login;
        prefs.startup.reviewing = true;
        prefs.leave_settings();
        assert!(!prefs.startup.reviewing);
        prefs.startup.reviewing = true;
        let mut app = Launcher::new(Default::default(), true);
        app.options
            .insert("_settings_tab".into(), "appearance".into());
        prefs.redirect_settings(&mut app);
        assert!(!prefs.startup.reviewing);
        assert!(check(Some(Status::Off)).is_err());
    }

    #[test]
    fn demo_toggles_only_in_memory() {
        let mut app = Launcher::new(Default::default(), true);
        for desired in [true, false] {
            preference(&mut app, desired).unwrap();
            assert_eq!(app.options["launch_at_login"], desired);
        }
    }
}
