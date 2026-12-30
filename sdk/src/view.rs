//! Interactive ABI v1 commands. The host owns navigation and confirmation.
//! The guest renders a typed view and receives the resulting events.
use super::{Context, Error, Fields, MAX, Result, abi, frame, header, http};
use std::collections::BTreeSet;

#[derive(Debug, PartialEq, Eq)]
pub enum Trigger<'a> {
    Command {
        name: &'a str,
        arg: &'a str,
    },
    Inline(&'a str),
    Widget(&'a str),
    Schedule(&'a str),
    Alarm(&'a str),
    Notification {
        id: &'a str,
        action_id: &'a str,
        item_id: &'a str,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub struct SettingEntry<'a> {
    pub id: &'a str,
    pub value: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Platform {
    MacOS,
    Linux,
    Windows,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Environment<'a> {
    pub platform: Platform,
    pub theme: Theme,
    pub locale: &'a str,
    pub tz: &'a str,
    pub rtl: bool,
    pub reduced_motion: bool,
    pub high_contrast: bool,
    pub text_scale_pct: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TrapInfo<'a> {
    pub reason: &'a str,
    pub fuel_used: u64,
    pub at_ms: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct InitContext<'a> {
    pub trigger: Trigger<'a>,
    pub slug: &'a str,
    pub version: &'a str,
    pub settings: Vec<SettingEntry<'a>>,
    pub selection: Option<&'a str>,
    pub env: Environment<'a>,
    pub now_ms: i64,
    pub mono_ms: u64,
    pub last_trap: Option<TrapInfo<'a>>,
}

impl<'a> Fields<'a> {
    fn text_or(&self, key: &str, fallback: &'a str) -> Result<&'a str> {
        self.get(key).map_or(Ok(fallback), |mut v| v.text())
    }
    fn flag(&self, key: &str) -> Result<bool> {
        match self.get(key).map(|v| v.0) {
            None | Some([0xf4]) => Ok(false),
            Some([0xf5]) => Ok(true),
            _ => Err(Error::Transfer),
        }
    }
    fn selection(&self) -> Result<Option<&'a str>> {
        match self.get("sel") {
            None | Some(super::Reader([0xf6])) => Ok(None),
            Some(mut value) => Ok(Some(value.text()?)),
        }
    }
    fn trigger(&self) -> Result<Option<Trigger<'a>>> {
        let trigger = self.required("tr")?.fields()?;
        let name = || trigger.required("n")?.text();
        Ok(match trigger.required("t")?.text()? {
            "cmd" => Some(Trigger::Command {
                name: name()?,
                arg: trigger.text_or("a", "")?,
            }),
            "inline" => Some(Trigger::Inline(name()?)),
            "widget" => Some(Trigger::Widget(name()?)),
            "sched" => Some(Trigger::Schedule(name()?)),
            "alarm" => Some(Trigger::Alarm(trigger.required("i")?.text()?)),
            "notif" => Some(Trigger::Notification {
                id: trigger.required("i")?.text()?,
                action_id: trigger.text_or("a", "")?,
                item_id: trigger.text_or("m", "")?,
            }),
            _ => None,
        })
    }
    fn settings(&self, key: &str) -> Result<Vec<SettingEntry<'a>>> {
        let Some(mut rows) = self.get(key) else {
            return Ok(Vec::new());
        };
        let n = rows.size(4)?;
        if n > 4096 {
            return Err(Error::TooLarge);
        }
        let mut settings = Vec::with_capacity(n);
        for _ in 0..n {
            let row = rows.fields()?;
            settings.push(SettingEntry {
                id: row.required("i")?.text()?,
                value: row.text_or("v", "")?,
            });
        }
        Ok(settings)
    }
}

impl Context {
    pub fn trigger(&self) -> Result<Option<Trigger<'_>>> {
        frame(self.bytes())?.trigger()
    }

    /// Borrow initialization data for this callback. Unknown map keys are ignored.
    pub fn decode(&self) -> Result<InitContext<'_>> {
        let fields = frame(self.bytes())?;
        let plugin = fields.required("pl")?.fields()?;
        let env = fields
            .get("env")
            .map_or_else(|| Ok(Fields(Vec::new())), |mut v| v.fields())?;
        let last_trap = match fields.get("trap") {
            None | Some(super::Reader([0xf6])) => None,
            Some(mut raw) => {
                let trap = raw.fields()?;
                Some(TrapInfo {
                    reason: trap.required("r")?.text()?,
                    fuel_used: trap.get("f").map_or(Ok(0), |mut v| v.count(0))?,
                    at_ms: trap.get("a").map_or(Ok(0), super::Reader::signed)?,
                })
            }
        };
        Ok(InitContext {
            trigger: fields.trigger()?.ok_or(Error::Transfer)?,
            slug: plugin.required("s")?.text()?,
            version: plugin.required("v")?.text()?,
            settings: fields.settings("cfg")?,
            selection: fields.selection()?,
            env: Environment {
                platform: match env.text_or("p", "macos")? {
                    "macos" => Platform::MacOS,
                    "linux" => Platform::Linux,
                    "windows" => Platform::Windows,
                    _ => return Err(Error::Transfer),
                },
                theme: match env.text_or("th", "dark")? {
                    "dark" => Theme::Dark,
                    "light" => Theme::Light,
                    _ => return Err(Error::Transfer),
                },
                locale: env.text_or("l", "en-US")?,
                tz: env.text_or("tz", "UTC")?,
                rtl: env.flag("rtl")?,
                reduced_motion: env.flag("rm")?,
                high_contrast: env.flag("hc")?,
                text_scale_pct: env
                    .get("ts")
                    .map_or(Ok(100), |mut v| v.count(0))?
                    .try_into()
                    .map_err(|_| Error::Transfer)?,
            },
            now_ms: fields.get("now").map_or(Ok(0), super::Reader::signed)?,
            mono_ms: fields.get("mono").map_or(Ok(0), |mut v| v.count(0))?,
            last_trap,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event<'a> {
    Launch {
        trigger: Trigger<'a>,
        selection: Option<&'a str>,
        now_ms: i64,
    },
    SettingsChanged(Vec<SettingEntry<'a>>),
    PasteDone {
        id: u64,
        result: std::result::Result<(), super::Failure<'a>>,
    },
    Suspend,
    Resume,
    Query {
        text: &'a str,
        composing: bool,
    },
    Select(&'a str),
    Action {
        id: &'a str,
        item_id: &'a str,
    },
    FieldChange(FieldEntry<'a>),
    Submit(Vec<FieldEntry<'a>>),
    Tick {
        id: super::timer::TimerId,
        now_ms: i64,
        mono_ms: u64,
        dt_ms: u32,
    },
    Continue,
    EndReached,
    Back,
    Refresh {
        user: bool,
    },
    Http(http::Event<'a>),
}

impl Event<'_> {
    /// Classify the ABI event. The host still enforces every capability.
    pub fn is_user_gesture(&self) -> bool {
        matches!(
            self,
            Self::Launch {
                trigger: Trigger::Command { .. },
                ..
            } | Self::Action { .. }
                | Self::Submit(_)
                | Self::Refresh { user: true }
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct FieldEntry<'a> {
    pub id: &'a str,
    pub value: FieldValue<'a>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum FieldValue<'a> {
    Text(&'a str),
    Check(bool),
    Choice(&'a str),
}

fn field_entry<'a>(entry: &super::Fields<'a>) -> Result<FieldEntry<'a>> {
    let id = entry.required("i")?.text()?;
    identifier(id)?;
    let field = entry.required("v")?.fields()?;
    let value = match field.required("t")?.text()? {
        "bool" => FieldValue::Check(match field.required("v")?.0 {
            [0xf4] => false,
            [0xf5] => true,
            _ => return Err(Error::Transfer),
        }),
        tag @ ("text" | "choice") => {
            let text = field.get("v").map_or(Ok(""), |mut v| v.text())?;
            if text.len() > 16384 {
                return Err(Error::TooLarge);
            }
            if tag == "choice" {
                FieldValue::Choice(text)
            } else {
                FieldValue::Text(text)
            }
        }
        _ => return Err(Error::Transfer),
    };
    Ok(FieldEntry { id, value })
}

pub fn decode(bytes: &[u8]) -> Result<Option<Event<'_>>> {
    let fields = frame(bytes)?;
    let id = || fields.required("i")?.text();
    Ok(Some(match fields.required("t")?.text()? {
        "launch" => Event::Launch {
            trigger: fields.trigger()?.ok_or(Error::Transfer)?,
            selection: fields.selection()?,
            now_ms: fields.get("now").map_or(Ok(0), super::Reader::signed)?,
        },
        "settings" => Event::SettingsChanged(fields.settings("s")?),
        "pdone" => Event::PasteDone {
            id: fields.required("i")?.count(0)?,
            result: match fields.get("err") {
                Some(mut e) => Err(super::failure(e.fields()?)?),
                None => Ok(()),
            },
        },
        "suspend" => Event::Suspend,
        "resume" => Event::Resume,
        "query" => Event::Query {
            text: fields.text_or("q", "")?,
            composing: fields.flag("c")?,
        },
        "select" => Event::Select(id()?),
        "action" => Event::Action {
            id: id()?,
            item_id: fields.get("m").map_or(Ok(""), |mut v| v.text())?,
        },
        "field" => Event::FieldChange(field_entry(&fields)?),
        "submit" => {
            let mut entries = Vec::new();
            let mut ids = BTreeSet::new();
            if let Some(mut items) = fields.get("f") {
                let n = items.size(4)?;
                if n > 64 {
                    return Err(Error::TooLarge);
                }
                for _ in 0..n {
                    let entry = field_entry(&items.fields()?)?;
                    if !ids.insert(entry.id) {
                        return Err(Error::Rejected);
                    }
                    entries.push(entry);
                }
            }
            Event::Submit(entries)
        }
        "tick" => {
            let clock = super::timer::clock(&fields)?;
            Event::Tick {
                id: super::timer::TimerId(fields.required("i")?.count(0)?),
                now_ms: clock.now_ms,
                mono_ms: clock.mono_ms,
                dt_ms: fields
                    .required("dt")?
                    .count(0)?
                    .try_into()
                    .map_err(|_| Error::Transfer)?,
            }
        }
        "cont" => Event::Continue,
        "end" => Event::EndReached,
        "back" => Event::Back,
        "refresh" => Event::Refresh {
            user: match fields.required("r")?.text()? {
                "user" => true,
                "poll" => false,
                _ => return Err(Error::Transfer),
            },
        },
        "hhead" | "chunk" | "hdone" => return Ok(http::decode(bytes)?.map(Event::Http)),
        _ => return Ok(None),
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Unchanged,
    Redraw,
}

#[derive(Default)]
pub struct Action {
    pub id: String,
    pub title: String,
    pub icon: String,
    /// Display hint. The host selects and routes actions.
    pub shortcut: String,
    pub destructive: bool,
    pub confirm: String,
}

#[derive(Default)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub tint: String,
    pub keywords: Vec<String>,
    pub completion: String,
    pub accessory: String,
    pub detail_md: String,
    pub actions: Vec<Action>,
}

#[derive(Default)]
pub struct Section {
    pub title: String,
    pub items: Vec<Item>,
}

#[derive(Default)]
pub struct List {
    pub placeholder: String,
    pub host_filter: bool,
    pub loading: bool,
    pub error: String,
    pub selected: Option<String>,
    pub sections: Vec<Section>,
    pub empty_title: String,
    pub empty_message: String,
    pub show_detail: bool,
    pub can_go_back: bool,
    pub actions: Vec<Action>,
}

#[derive(Default)]
pub struct Detail {
    pub title: String,
    pub loading: bool,
    pub error: String,
    pub markdown: String,
    pub metadata: Vec<(String, String)>,
    pub pin_bottom: bool,
    pub can_go_back: bool,
    pub actions: Vec<Action>,
}

#[derive(Default)]
pub struct Grid {
    pub placeholder: String,
    pub host_filter: bool,
    pub loading: bool,
    pub error: String,
    /// The desktop supports two to eight columns, defaulting to five.
    pub columns: Option<u8>,
    pub selected: Option<String>,
    pub items: Vec<Item>,
    pub empty_title: String,
    pub empty_message: String,
    pub can_go_back: bool,
    pub actions: Vec<Action>,
}

#[derive(Default)]
pub struct Form {
    pub title: String,
    pub submit_label: String,
    pub loading: bool,
    pub fields: Vec<Field>,
    pub error: String,
    pub can_go_back: bool,
    pub actions: Vec<Action>,
}

pub struct Field {
    pub id: String,
    pub label: String,
    pub input: Input,
    pub error: String,
}

pub enum Input {
    Text {
        placeholder: String,
        value: String,
    },
    TextArea {
        placeholder: String,
        value: String,
    },
    Checkbox(bool),
    /// Options are (value, display label) pairs in visible order.
    Dropdown {
        options: Vec<(String, String)>,
        value: String,
    },
}

#[derive(Default)]
pub struct WidgetCard {
    pub title: String,
    pub value: String,
    pub detail: String,
    pub icon: String,
    pub loading: bool,
    pub error: String,
    pub command: String,
    pub arg: String,
}

pub enum View {
    Widget(WidgetCard),
    Grid(Grid),
    Form(Form),
    None,
    List(List),
    Detail(Detail),
    Inline {
        items: Vec<Item>,
        loading: bool,
        fallback_only: bool,
    },
}

// Every ABI map we emit has fewer than 24 fields. Keep a one-byte
// definite-length header and count the optional fields as we emit them.
struct Map<'a> {
    out: &'a mut Vec<u8>,
    at: usize,
}
fn text(out: &mut Vec<u8>, value: &str) -> Result {
    if value.len() > MAX || out.len() + value.len() + 5 > MAX {
        return Err(Error::TooLarge);
    }
    header(out, 0x60, value.len() as u32);
    out.extend_from_slice(value.as_bytes());
    Ok(())
}
fn identifier(id: &str) -> Result {
    if id.is_empty() || id.len()>1024 || id.chars().any(|c| c.is_control() || matches!(c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}')) {
        return Err(Error::Rejected);
    }
    Ok(())
}
impl<'a> Map<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        let at = out.len();
        out.push(0xa0);
        Self { out, at }
    }
    fn key(&mut self, key: &str) -> Result {
        if self.out[self.at] >= 0xb7 {
            return Err(Error::TooLarge);
        }
        self.out[self.at] += 1;
        text(self.out, key)
    }
    fn put(&mut self, key: &str, value: &str) -> Result {
        self.key(key)?;
        text(self.out, value)
    }
    fn optional(&mut self, key: &str, value: &str) -> Result {
        if !value.is_empty() {
            self.put(key, value)?;
        }
        Ok(())
    }
    fn flag(&mut self, key: &str, value: bool) -> Result {
        if value {
            self.key(key)?;
            self.out.push(0xf5);
        }
        Ok(())
    }
    fn array<T>(
        &mut self,
        key: &str,
        items: &[T],
        max: usize,
        mut write: impl FnMut(&mut Vec<u8>, &T) -> Result,
    ) -> Result {
        if items.len() > max {
            return Err(Error::TooLarge);
        }
        if !items.is_empty() {
            self.key(key)?;
            header(self.out, 0x80, items.len() as u32);
            for item in items {
                write(self.out, item)?;
            }
        }
        Ok(())
    }
    fn actions(&mut self, actions: &[Action]) -> Result {
        let mut ids = BTreeSet::new();
        self.array("a", actions, 64, |out, action| {
            identifier(&action.id)?;
            if !ids.insert(action.id.clone()) || action.title.trim().is_empty() {
                return Err(Error::Rejected);
            }
            let mut m = Map::new(out);
            m.put("i", &action.id)?;
            m.put("t", &action.title)?;
            m.optional("ic", &action.icon)?;
            m.optional("sc", &action.shortcut)?;
            m.flag("d", action.destructive)?;
            m.optional("cf", &action.confirm)
        })
    }
    fn empty(&mut self, title: &str, message: &str) -> Result {
        if !title.is_empty() || !message.is_empty() {
            self.key("em")?;
            let mut empty = Map::new(self.out);
            empty.put("t", title)?;
            empty.optional("m", message)?;
        }
        Ok(())
    }
    fn items(&mut self, items: &[Item], ids: &mut BTreeSet<String>, grid: bool) -> Result {
        self.array("it", items, 128, |out, item| {
            identifier(&item.id)?;
            if ids.len() == 128 {
                return Err(Error::TooLarge);
            }
            if !ids.insert(item.id.clone()) {
                return Err(Error::Rejected);
            }
            let mut m = Map::new(out);
            m.put("i", &item.id)?;
            m.put("t", &item.title)?;
            m.optional("s", &item.subtitle)?;
            m.optional("ic", &item.icon)?;
            m.optional("tn", &item.tint)?;
            m.array("kw", &item.keywords, 64, |out, k| text(out, k))?;
            if !grid {
                m.optional("cp", &item.completion)?;
                m.optional("ac", &item.accessory)?;
                m.optional("md", &item.detail_md)?;
            }
            m.actions(&item.actions)
        })
    }
}

/// Encode one definite-length ABI v1 view for the output slot.
pub fn encode(view: &View) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut m = Map::new(&mut out);
    let mut ids = BTreeSet::new();
    match view {
        View::None => m.put("t", "none")?,
        View::Widget(card) => {
            for value in [&card.command, &card.arg] {
                if !value.is_empty() {
                    identifier(value)?;
                }
            }
            m.put("t", "widget")?;
            m.put("ti", &card.title)?;
            m.optional("v", &card.value)?;
            m.optional("d", &card.detail)?;
            m.optional("ic", &card.icon)?;
            m.flag("ld", card.loading)?;
            m.optional("er", &card.error)?;
            m.optional("cm", &card.command)?;
            m.optional("ar", &card.arg)?;
        }
        View::List(list) => {
            m.put("t", "list")?;
            m.optional("ph", &list.placeholder)?;
            if list.host_filter {
                m.put("fm", "host")?;
            }
            m.flag("ld", list.loading)?;
            m.optional("er", &list.error)?;
            if let Some(id) = &list.selected {
                identifier(id)?;
                m.put("sl", id)?;
            }
            m.array("sc", &list.sections, 128, |out, section| {
                let mut section_map = Map::new(out);
                section_map.optional("t", &section.title)?;
                section_map.items(&section.items, &mut ids, false)
            })?;
            m.empty(&list.empty_title, &list.empty_message)?;
            m.flag("sd", list.show_detail)?;
            m.flag("bk", list.can_go_back)?;
            m.actions(&list.actions)?;
        }
        View::Grid(grid) => {
            m.put("t", "grid")?;
            m.optional("ph", &grid.placeholder)?;
            if grid.host_filter {
                m.put("fm", "host")?;
            }
            m.flag("ld", grid.loading)?;
            m.optional("er", &grid.error)?;
            if let Some(columns) = grid.columns {
                if !(2..=8).contains(&columns) {
                    return Err(Error::Rejected);
                }
                if columns != 5 {
                    m.key("co")?;
                    m.out.push(columns);
                }
            }
            if let Some(id) = &grid.selected {
                identifier(id)?;
                m.put("sl", id)?;
            }
            m.items(&grid.items, &mut ids, true)?;
            m.empty(&grid.empty_title, &grid.empty_message)?;
            m.flag("bk", grid.can_go_back)?;
            m.actions(&grid.actions)?;
        }
        View::Form(form) => {
            m.put("t", "form")?;
            m.optional("ti", &form.title)?;
            if form.submit_label != "Submit" {
                m.optional("sb", &form.submit_label)?;
            }
            m.flag("ld", form.loading)?;
            m.array("f", &form.fields, 64, |out, field| {
                identifier(&field.id)?;
                if !ids.insert(field.id.clone()) {
                    return Err(Error::Rejected);
                }
                let mut f = Map::new(out);
                let kind = match &field.input {
                    Input::Text { .. } => "text",
                    Input::TextArea { .. } => "area",
                    Input::Checkbox(_) => "check",
                    Input::Dropdown { .. } => "drop",
                };
                f.put("t", kind)?;
                f.put("i", &field.id)?;
                f.optional("l", &field.label)?;
                match &field.input {
                    Input::Text { placeholder, value } | Input::TextArea { placeholder, value } => {
                        f.optional("ph", placeholder)?;
                        f.optional("v", value)?;
                    }
                    Input::Checkbox(value) => f.flag("v", *value)?,
                    Input::Dropdown { options, value } => {
                        let mut seen = BTreeSet::new();
                        f.array("o", options, 64, |out, (value, label)| {
                            if !seen.insert(value.clone()) {
                                return Err(Error::Rejected);
                            }
                            let mut option = Map::new(out);
                            option.put("v", value)?;
                            option.put("l", label)
                        })?;
                        f.optional("v", value)?;
                    }
                }
                f.optional("er", &field.error)
            })?;
            m.optional("er", &form.error)?;
            m.flag("bk", form.can_go_back)?;
            m.actions(&form.actions)?;
        }
        View::Detail(detail) => {
            m.put("t", "detail")?;
            m.optional("ti", &detail.title)?;
            m.flag("ld", detail.loading)?;
            m.optional("er", &detail.error)?;
            m.optional("md", &detail.markdown)?;
            m.array("mt", &detail.metadata, 64, |out, (label, value)| {
                let mut row = Map::new(out);
                row.put("l", label)?;
                row.put("v", value)
            })?;
            m.flag("pb", detail.pin_bottom)?;
            m.flag("bk", detail.can_go_back)?;
            m.actions(&detail.actions)?;
        }
        View::Inline {
            items,
            loading,
            fallback_only,
        } => {
            m.put("t", "inline")?;
            m.items(items, &mut ids, false)?;
            m.flag("ld", *loading)?;
            m.flag("fb", *fallback_only)?;
        }
    }
    if out.len() > MAX {
        return Err(Error::TooLarge);
    }
    Ok(out)
}

#[doc(hidden)]
pub fn update(len: u32, callback: fn(Event<'_>) -> Result<Change>) -> u32 {
    match abi::input(len).and_then(|input| match decode(&input)? {
        Some(event) => callback(event),
        None => Ok(Change::Unchanged),
    }) {
        Ok(Change::Unchanged) => 0,
        Ok(Change::Redraw) => 1,
        Err(_) => 2,
    }
}

#[doc(hidden)]
pub fn render(callback: fn() -> Result<View>) -> u32 {
    match callback().and_then(|view| encode(&view)) {
        Ok(bytes) => {
            abi::view(&bytes);
            0
        }
        Err(_) => 2,
    }
}

#[doc(hidden)]
pub fn launch<'a>(
    context: &'a Context,
    callback: impl FnOnce(Event<'a>) -> Result<Change>,
) -> Result {
    let init = context.decode()?;
    callback(Event::Launch {
        trigger: init.trigger,
        selection: init.selection,
        now_ms: init.now_ms,
    })?;
    Ok(())
}

/// Export an interactive command. Render callbacks must not call host services.
/// Omitting the initializer delivers one Launch event to the update callback instead.
#[macro_export]
macro_rules! interactive {
    ($update:path,$render:path) => {
        $crate::instant!(@export |ctx| $crate::view::launch(ctx, $update), |len| $crate::view::update(len, $update), || $crate::view::render($render));
    };
    ($init:path,$update:path,$render:path) => {
        $crate::instant!(@export $init, |len| $crate::view::update(len, $update), || $crate::view::render($render));
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_failure_matches_abi_status_for_callbacks_and_encoding() {
        assert_eq!(render(|| Ok(View::None)), 0);
        assert_eq!(render(|| Err(Error::Rejected)), 2);
        assert_eq!(
            render(|| Ok(View::Grid(Grid {
                columns: Some(0),
                ..Default::default()
            }))),
            2
        );
    }

    #[test]
    fn triggers_and_keyboard_actions_keep_their_identifiers() {
        let ctx = Context(b"\xa1\x62tr\xa3\x61t\x63cmd\x61n\x64show\x61a\x61x".to_vec());
        assert_eq!(
            ctx.trigger(),
            Ok(Some(Trigger::Command {
                name: "show",
                arg: "x"
            }))
        );
        for (raw, event) in [
            (&b"\xa2\x61t\x66select\x61i\x61v"[..], Event::Select("v")),
            (
                b"\xa3\x61t\x66action\x61i\x64open\x61m\x61v",
                Event::Action {
                    id: "open",
                    item_id: "v",
                },
            ),
            (
                b"\xa2\x61t\x66action\x61i\x64open",
                Event::Action {
                    id: "open",
                    item_id: "",
                },
            ),
            (
                b"\xa3\x61t\x65query\x61q\x63\xe6\x97\xa5\x61c\xf5",
                Event::Query {
                    text: "日",
                    composing: true,
                },
            ),
            (b"\xa1\x61t\x64back", Event::Back),
            (b"\xa1\x61t\x63end", Event::EndReached),
            (
                b"\xa2\x61t\x67refresh\x61r\x64user",
                Event::Refresh { user: true },
            ),
        ] {
            assert_eq!(decode(raw), Ok(Some(event)));
        }
        assert_eq!(decode(b"\xa1\x61t\x66action"), Err(Error::Transfer));
        assert_eq!(decode(b"\xa2\x61t\x65query\x61c\x01"), Err(Error::Transfer));
    }

    fn item(id: &str) -> Item {
        Item {
            id: id.into(),
            title: "Venus".into(),
            actions: vec![Action {
                id: "open".into(),
                title: "Show".into(),
                shortcut: "Enter".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }
    #[test]
    fn list_and_detail_match_the_abi_key_layout() {
        let list = View::List(List {
            host_filter: true,
            sections: vec![Section {
                title: String::new(),
                items: vec![item("v")],
            }],
            ..Default::default()
        });
        assert_eq!(encode(&list).unwrap(),
            b"\xa3\x61t\x64list\x62fm\x64host\x62sc\x81\xa1\x62it\x81\xa3\x61i\x61v\x61t\x65Venus\x61a\x81\xa3\x61i\x64open\x61t\x64Show\x62sc\x65Enter");
        let detail = View::Detail(Detail {
            markdown: "Text".into(),
            can_go_back: true,
            actions: vec![Action {
                id: "del".into(),
                title: "Remove".into(),
                destructive: true,
                confirm: "Sure?".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        assert_eq!(encode(&detail).unwrap(),
            b"\xa4\x61t\x66detail\x62md\x64Text\x62bk\xf5\x61a\x81\xa4\x61i\x63del\x61t\x66Remove\x61d\xf5\x62cf\x65Sure?");
        assert_eq!(encode(&View::None).unwrap(), crate::NONE);
    }
    #[test]
    fn ambiguous_or_oversized_targets_are_rejected() {
        let inline = |items| View::Inline {
            items,
            loading: false,
            fallback_only: false,
        };
        for id in ["", "zero\u{200b}width", "a\nb"] {
            assert_eq!(encode(&inline(vec![item(id)])), Err(Error::Rejected));
        }
        assert_eq!(
            encode(&inline(vec![item("v"), item("v")])),
            Err(Error::Rejected)
        );
        let mut duplicate = item("v");
        duplicate.actions.push(Action {
            id: "open".into(),
            title: "Other".into(),
            ..Default::default()
        });
        assert_eq!(encode(&inline(vec![duplicate])), Err(Error::Rejected));
        assert_eq!(
            encode(&inline((0..129).map(|n| item(&n.to_string())).collect())),
            Err(Error::TooLarge)
        );
        assert_eq!(
            encode(&View::Detail(Detail {
                markdown: "x".repeat(MAX),
                ..Default::default()
            })),
            Err(Error::TooLarge)
        );
    }

    #[test]
    fn field_changes_and_submit_events_preserve_value_types_and_order() {
        let changed = b"\xa3\x61t\x65field\x61i\x61x\x61v\xa2\x61t\x64bool\x61v\xf5";
        assert_eq!(
            decode(changed),
            Ok(Some(Event::FieldChange(FieldEntry {
                id: "x",
                value: FieldValue::Check(true)
            })))
        );
        let submitted=b"\xa2\x61t\x66submit\x61f\x82\xa2\x61i\x61x\x61v\xa1\x61t\x64text\xa2\x61i\x61y\x61v\xa2\x61t\x66choice\x61v\x61a";
        assert_eq!(
            decode(submitted),
            Ok(Some(Event::Submit(vec![
                FieldEntry {
                    id: "x",
                    value: FieldValue::Text("")
                },
                FieldEntry {
                    id: "y",
                    value: FieldValue::Choice("a")
                },
            ])))
        );
        let mut duplicate = submitted.to_vec();
        *duplicate.iter_mut().find(|byte| **byte == b'y').unwrap() = b'x';
        assert_eq!(decode(&duplicate), Err(Error::Rejected));
        assert_eq!(
            decode(b"\xa3\x61t\x65field\x61i\x61x\x61v\xa1\x61t\x64bool"),
            Err(Error::Transfer)
        );
    }

    fn field(id: &str, input: Input) -> Field {
        Field {
            id: id.into(),
            label: String::new(),
            error: String::new(),
            input,
        }
    }

    #[test]
    fn form_encodes_multiline_and_choice_controls() {
        let form = View::Form(Form {
            submit_label: "Apply".into(),
            fields: vec![
                field(
                    "x",
                    Input::TextArea {
                        value: "a\nb".into(),
                        placeholder: String::new(),
                    },
                ),
                field(
                    "y",
                    Input::Dropdown {
                        options: vec![("a".into(), "A".into())],
                        value: "a".into(),
                    },
                ),
                field("z", Input::Checkbox(true)),
            ],
            ..Default::default()
        });
        assert_eq!(encode(&form).unwrap(), b"\xa3\x61t\x64form\x62sb\x65Apply\x61f\x83\xa3\x61t\x64area\x61i\x61x\x61v\x63a\nb\xa4\x61t\x64drop\x61i\x61y\x61o\x81\xa2\x61v\x61a\x61l\x61A\x61v\x61a\xa3\x61t\x65check\x61i\x61z\x61v\xf5");
        let duplicate = View::Form(Form {
            fields: vec![
                field("x", Input::Checkbox(false)),
                field("x", Input::Checkbox(true)),
            ],
            ..Default::default()
        });
        assert_eq!(encode(&duplicate), Err(Error::Rejected));
    }

    #[test]
    fn grid_column_limits_and_shared_row_fields() {
        let grid = |columns| {
            View::Grid(Grid {
                columns: Some(columns),
                items: vec![Item {
                    id: "x".into(),
                    title: "A".into(),
                    detail_md: "list only".into(),
                    ..Default::default()
                }],
                ..Default::default()
            })
        };
        assert_eq!(
            encode(&grid(2)).unwrap(),
            b"\xa3\x61t\x64grid\x62co\x02\x62it\x81\xa2\x61i\x61x\x61t\x61A"
        );
        assert_eq!(encode(&grid(9)), Err(Error::Rejected));
    }
    #[test]
    fn launch_distinguishes_trigger_kind_and_real_gestures() {
        let launch =
            b"\xa4\x61t\x66launch\x62tr\xa2\x61t\x63cmd\x61n\x64show\x63sel\x61x\x63now\x21";
        let event = decode(launch).unwrap().unwrap();
        assert!(event.is_user_gesture());
        assert_eq!(
            event,
            Event::Launch {
                trigger: Trigger::Command {
                    name: "show",
                    arg: ""
                },
                selection: Some("x"),
                now_ms: -2
            }
        );
        let notification =
            b"\xa3\x61t\x66launch\x62tr\xa3\x61t\x65notif\x61i\x61z\x61a\x61x\x63sel\xf6";
        let event = decode(notification).unwrap().unwrap();
        assert!(!event.is_user_gesture());
        assert_eq!(
            event,
            Event::Launch {
                trigger: Trigger::Notification {
                    id: "z",
                    action_id: "x",
                    item_id: ""
                },
                selection: None,
                now_ms: 0
            }
        );
        assert!(Event::Submit(Vec::new()).is_user_gesture());
        assert!(
            Event::Action {
                id: "open",
                item_id: ""
            }
            .is_user_gesture()
        );
        assert!(Event::Refresh { user: true }.is_user_gesture());
        assert!(!Event::Refresh { user: false }.is_user_gesture());
        assert!(!Event::Select("x").is_user_gesture());
        assert_eq!(
            decode(b"\xa2\x61t\x66launch\x62tr\xa1\x61t\x64nope"),
            Err(Error::Transfer)
        );
    }
    #[test]
    fn initial_context_keeps_environment_settings_and_trap() {
        let init = Context(
            b"\xa8\x62tr\xa2\x61t\x65sched\x61n\x61q\
          \x62pl\xa2\x61s\x61x\x61v\x611\
          \x63env\xa5\x61p\x65linux\x62th\x65light\x62rm\xf5\x62hc\xf5\x62ts\x18\x7d\
          \x63cfg\x81\xa2\x61i\x61k\x61v\x61v\
          \x63sel\x60\x63now\x20\x64mono\x09\
          \x64trap\xa3\x61r\x61r\x61f\x01\x61a\x21"
                .to_vec(),
        );
        let data = init.decode().unwrap();
        assert_eq!(data.trigger, Trigger::Schedule("q"));
        assert_eq!((data.slug, data.version), ("x", "1"));
        assert_eq!(
            (data.now_ms, data.mono_ms, data.selection),
            (-1, 9, Some(""))
        );
        assert_eq!(
            data.settings,
            [SettingEntry {
                id: "k",
                value: "v"
            }]
        );
        assert_eq!(data.env.platform, Platform::Linux);
        assert_eq!(data.env.theme, Theme::Light);
        assert_eq!(
            (data.env.locale, data.env.tz, data.env.text_scale_pct),
            ("en-US", "UTC", 125)
        );
        assert!(data.env.reduced_motion && data.env.high_contrast && !data.env.rtl);
        assert_eq!(
            data.last_trap,
            Some(TrapInfo {
                reason: "r",
                fuel_used: 1,
                at_ms: -2
            })
        );
        let minimal = Context(
            b"\xa2\x62tr\xa2\x61t\x65alarm\x61i\x61a\x62pl\xa2\x61s\x61x\x61v\x611".to_vec(),
        );
        let data = minimal.decode().unwrap();
        assert_eq!(data.trigger, Trigger::Alarm("a"));
        assert_eq!(
            (data.env.platform, data.env.theme, data.env.text_scale_pct),
            (Platform::MacOS, Theme::Dark, 100)
        );
        assert!(data.last_trap.is_none() && data.settings.is_empty());
    }
    #[test]
    fn background_events_validate_field_types_and_limits() {
        assert_eq!(decode(b"\xa1\x61t\x67suspend"), Ok(Some(Event::Suspend)));
        assert_eq!(decode(b"\xa1\x61t\x66resume"), Ok(Some(Event::Resume)));
        assert_eq!(
            decode(b"\xa2\x61t\x68settings\x61s\x82\xa1\x61i\x61a\xa2\x61i\x61b\x61v\x61x"),
            Ok(Some(Event::SettingsChanged(vec![
                SettingEntry { id: "a", value: "" },
                SettingEntry {
                    id: "b",
                    value: "x"
                }
            ])))
        );
        assert_eq!(
            decode(b"\xa2\x61t\x68settings\x61s\x81\xa1\x61i\x00"),
            Err(Error::Transfer)
        );
        let mut many = b"\xa2\x61t\x68settings\x61s\x99\x10\x01".to_vec();
        many.extend_from_slice(&[0xa0; 4097]);
        assert_eq!(decode(&many), Err(Error::TooLarge));
        assert_eq!(
            decode(b"\xa2\x61t\x65pdone\x61i\x04"),
            Ok(Some(Event::PasteDone {
                id: 4,
                result: Ok(())
            }))
        );
        assert_eq!(
            decode(b"\xa3\x61t\x65pdone\x61i\x04\x63err\xa1\x61k\x66denied"),
            Ok(Some(Event::PasteDone {
                id: 4,
                result: Err(crate::Failure {
                    kind: crate::FailureKind::Denied,
                    detail: ""
                })
            }))
        );
        assert_eq!(decode(b"\xa2\x61t\x65pdone\x61i\x20"), Err(Error::Transfer));
    }
    #[test]
    fn widget_omits_defaults_and_retains_multiline_detail() {
        let mut card = WidgetCard {
            title: "T".into(),
            ..Default::default()
        };
        assert_eq!(
            encode(&View::Widget(WidgetCard {
                title: "T".into(),
                ..Default::default()
            }))
            .unwrap(),
            b"\xa2\x61t\x66widget\x62ti\x61T"
        );
        card.detail = "a\nb".into();
        card.loading = true;
        card.command = "open".into();
        card.arg = "x".into();
        assert_eq!(
            encode(&View::Widget(card)).unwrap(),
            b"\xa6\x61t\x66widget\x62ti\x61T\x61d\x63a\nb\x62ld\xf5\x62cm\x64open\x62ar\x61x"
        );
        assert_eq!(
            encode(&View::Widget(WidgetCard {
                command: "a\nb".into(),
                ..Default::default()
            })),
            Err(Error::Rejected)
        );
    }
    #[test]
    fn no_init_adapter_delivers_one_launch_and_propagates_errors() {
        let context = Context(
            b"\xa4\x62tr\xa3\x61t\x63cmd\x61n\x61q\x61a\x61x\
            \x62pl\xa2\x61s\x61x\x61v\x611\x63sel\x61v\x63now\x18\x19"
                .to_vec(),
        );
        let mut calls = 0;
        launch(&context, |event| {
            calls += 1;
            assert_eq!(
                event,
                Event::Launch {
                    trigger: Trigger::Command {
                        name: "q",
                        arg: "x"
                    },
                    selection: Some("v"),
                    now_ms: 25
                }
            );
            Ok(Change::Unchanged)
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(
            launch(&context, |_| Err(Error::Rejected)),
            Err(Error::Rejected)
        );
        assert_eq!(
            launch(&Context(vec![0xa0]), |_| panic!("invalid context")),
            Err(Error::Transfer)
        );
    }
}
