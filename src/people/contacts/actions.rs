//! Construct a single-recipient link. Never accept a scheme from a contact.
use eframe::egui::{self, Key, Modifiers};
use serde_json::Value;
use std::{
    fmt::Write,
    process::{Command, Stdio},
};

fn email(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let (user, domain) = raw.split_once('@')?;
    if user.is_empty()
        || domain.is_empty()
        || raw.len() > 320
        || domain.contains('@')
        || raw
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || ",;<>".contains(c))
    {
        return None;
    }
    let mut encoded = String::new();
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || b"@+.-_".contains(&b) {
            encoded.push(char::from(b));
        } else {
            write!(encoded, "%{b:02X}").unwrap();
        }
    }
    Some(encoded)
}

fn phone(raw: &str) -> Option<String> {
    let mut result = String::new();
    for c in raw.chars() {
        if c.is_ascii_digit() || (c == '+' && result.is_empty()) {
            result.push(c);
        }
    }
    (!result.trim_start_matches('+').is_empty() && result.len() <= 64).then_some(result)
}

fn links(row: &Value, mac: bool) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let mail = row["emails"][0].as_str().and_then(email);
    if let Some(address) = &mail {
        out.push(("Compose Email", format!("mailto:{address}")));
    }
    if mac {
        let number = row["phones"][0].as_str().and_then(phone);
        if let Some(handle) = number.as_ref().or(mail.as_ref()) {
            let scheme = if number.is_some() { "sms" } else { "imessage" };
            out.push(("Messages", format!("{scheme}:{handle}")));
            out.push(("FaceTime Video", format!("facetime://{handle}")));
            out.push(("FaceTime Audio", format!("facetime-audio://{handle}")));
        }
    }
    out
}

fn copy_value(row: &Value, shift: bool) -> Option<&str> {
    let first = |key: &str| row[key][0].as_str().filter(|s| !s.is_empty());
    let mail = first("emails");
    let phone = first("phones");
    if shift {
        mail.and(phone)
    } else {
        mail.or(phone)
    }
}

// Backends can send either a high-level Copy or a key event. Handle each
// gesture only once and leave a selection in the search box to TextEdit.
pub(super) fn copy(ui: &egui::Ui, row: &Value, notice: &mut String) {
    let mut copied = None;
    ui.input_mut(|i| {
        let modifiers = i.modifiers;
        i.events.retain(|event| {
            let shift = match event {
                egui::Event::Copy => modifiers.shift,
                egui::Event::Key {
                    key: Key::C,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command && !modifiers.alt => modifiers.shift,
                _ => return true,
            };
            if let Some(value) = copy_value(row, shift) {
                copied = Some(value);
                return false;
            }
            true
        });
    });
    if let Some(value) = copied {
        ui.ctx().copy_text(value.to_owned());
        *notice = "Copied contact field".into();
    }
}

fn launch(link: &str) -> bool {
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    };
    let Ok(mut child) = Command::new(program)
        .arg(link)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    true
}

pub(super) fn show(ui: &mut egui::Ui, row: &Value, notice: &mut String) {
    let choices = links(row, cfg!(target_os = "macos"));
    let mut pick = None;
    if !choices.is_empty() {
        ui.menu_button("Actions", |ui| {
            for (label, url) in &choices {
                if ui.button(*label).clicked() {
                    pick = Some(url);
                    ui.close();
                }
            }
        });
    }
    for (label, url) in &choices {
        let key = match *label {
            "Compose Email" => Key::E,
            "Messages" => Key::M,
            _ => continue,
        };
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key)) {
            pick = Some(url);
        }
    }
    if let Some(url) = pick {
        notice.clear();
        if !launch(url) {
            *notice = "Could not open the contact action".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn copy_prefers_email_and_shift_requires_both_fields() {
        for (mail, phone, normal, shift) in [
            (None, None, None, None),
            (Some("e"), None, Some("e"), None),
            (None, Some("p"), Some("p"), None),
            (Some("e"), Some("p"), Some("e"), Some("p")),
        ] {
            let row = json!({"emails":[mail],"phones":[phone]});
            assert_eq!(copy_value(&row, false), normal);
            assert_eq!(copy_value(&row, true), shift);
        }
    }

    #[test]
    fn handles_are_data_and_phone_has_priority_for_messages() {
        let card = json!({"emails":["a+q?x@example.org"],"phones":["+1 (555) 010-0100"]});
        let actions = links(&card, true);
        assert_eq!(actions[0].1, "mailto:a+q%3Fx@example.org");
        assert_eq!(actions[1].1, "sms:+15550100100");
        assert_eq!(actions[3].1, "facetime-audio://+15550100100");
        assert_eq!(links(&card, false).len(), 1);
        assert_eq!(
            links(&json!({"emails":["ada@example.org"]}), true)[1].1,
            "imessage:ada@example.org"
        );
        for bad in ["a@b,c@d", "a@b\r\nCc:other", "a@", "@b", "a@b;c", "a@b@c"] {
            assert_eq!(email(bad), None);
        }
        assert_eq!(phone("+++"), None);
        assert!(links(&json!({}), true).is_empty());
    }
}
