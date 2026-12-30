//! Interactive placeholders use the same parser as CLI expansion. The launcher
//! collects at most three named fields and leaves later names literal.
use super::*;

#[derive(Default, Debug, PartialEq)]
pub struct Form {
    pub query: bool,
    pub fields: Vec<Field>,
    pub overflow: bool,
}

#[derive(Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub default: Option<String>,
    required: Option<bool>,
}

impl Field {
    pub fn required(&self) -> bool {
        self.required.unwrap_or(self.default.is_none())
    }
}

pub(super) fn parse(tag: &str) -> Option<Field> {
    let mut a = attrs(tag.strip_prefix("argument")?)?;
    let name = a.remove("name")?.trim().to_owned();
    if name.is_empty() {
        return None;
    }
    let default = a.remove("default");
    let required = if let Some(v) = a.remove("required") {
        Some(v.parse::<bool>().ok()?)
    } else if let Some(v) = a.remove("optional") {
        Some(!v.parse::<bool>().ok()?)
    } else {
        None
    };
    a.is_empty().then_some(Field {
        name,
        default,
        required,
    })
}

pub fn collect(mut text: &str) -> Form {
    let mut form = Form::default();
    while let Some((_, rest)) = text.split_once('{') {
        let Some(stop) = closing_brace(rest) else {
            break;
        };
        let tag = &rest[..stop];
        text = &rest[stop + 1..];
        if tag == "query" {
            form.query = true;
        } else if let Some(input) = parse(tag) {
            if let Some(first) = form.fields.iter_mut().find(|f| f.name == input.name) {
                first.default = first.default.take().or(input.default);
                first.required = first.required.or(input.required);
            } else if form.fields.len() == 3 {
                form.overflow = true;
            } else {
                form.fields.push(input);
            }
        }
    }
    form
}

pub(super) fn render(
    template: &str,
    query: Option<&str>,
    values: &[String],
) -> Result<String, String> {
    let form = collect(template);
    if query.is_some_and(|q| form.query && q.trim().is_empty()) {
        return Err("Enter a search term.".into());
    }
    if values.len() != form.fields.len() {
        return Err("Template changed. Refresh and retry.".into());
    }
    let mut inputs = Fields::new();
    for (field, value) in form.fields.iter().zip(values) {
        if field.required() && value.trim().is_empty() {
            return Err("Fill in all required fields.".into());
        }
        inputs.insert(field.name.clone(), value.clone());
    }
    let result = expand_template(
        template,
        Local::now().naive_local(),
        &Fields::new(),
        query,
        Some(&inputs),
    )?;
    if query.is_some() && !allowed(&result) {
        return Err("Invalid expanded URL.".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matching_names_inherit_defaults_and_excess_fields_remain_literal() {
        let template = r#"{argument name="Who"} / {argument name="Who" default="team"} / {argument name="A"} / {argument name="B" optional} / {argument name="C"}"#;
        let form = collect(template);
        assert_eq!(form.fields.len(), 3);
        assert!(
            form.overflow
                && !form.fields[0].required()
                && form.fields[1].required()
                && !form.fields[2].required()
        );
        assert_eq!(form.fields[0].default.as_deref(), Some("team"));
        assert!(render(template, None, &["team".into(), "".into(), "".into()]).is_err());
        assert_eq!(
            render(template, None, &["team".into(), "{date}".into(), "".into()]).unwrap(),
            r#"team / team / {date} /  / {argument name="C"}"#
        );
        for bad in [
            r#"{argument name="A" optional required}"#,
            r#"{argument name="A" unknown="1"}"#,
            r#"{argument name=" "}"#,
        ] {
            assert!(collect(bad).fields.is_empty());
        }
    }

    #[test]
    fn named_and_query_values_are_encoded_exactly_once_and_never_reparsed() {
        let template = r#"https://example.test/{argument name="Owner"}/{argument name="Repo"}/{argument name="Owner"}?q={query}"#;
        let values = ["my org".into(), "a&b/c {query}".into()];
        assert!(render(template, Some(""), &values).is_err());
        assert_eq!(
            render(template, Some(r#"{argument name="Owner"} bug"#), &values).unwrap(),
            "https://example.test/my%20org/a%26b%2Fc%20%7Bquery%7D/my%20org?q=%7Bargument%20name%3D%22Owner%22%7D%20bug"
        );
        assert_eq!(
            render(
                r#"{argument name="clipboard"}{clipboard}"#,
                None,
                &["value".into()]
            )
            .unwrap(),
            "value"
        );
    }
}
