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
