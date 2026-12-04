use serde_json::Value;

use crate::Received;

/// What the listener answers. `{{query.NAME}}` and `{{body.a.b}}` in the body
/// take the request's value — the challenge echoes providers ask for (Meta's
/// `hub.challenge`, Slack's `challenge`). A missing value is empty; any other
/// `{{ }}` stays as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

impl Default for Reply {
    fn default() -> Self {
        Self {
            status: 200,
            body: String::new(),
        }
    }
}

pub fn fill(template: &str, r: &Received) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start..].find("}}") else {
            break;
        };
        out.push_str(&rest[..start]);
        let whole = &rest[start..start + len + 2];
        match value(whole[2..whole.len() - 2].trim(), r) {
            Some(v) => out.push_str(&v),
            None => out.push_str(whole),
        }
        rest = &rest[start + len + 2..];
    }
    out.push_str(rest);
    out
}

fn value(tag: &str, r: &Received) -> Option<String> {
    if let Some(name) = tag.strip_prefix("query.") {
        let query = r.target.split_once('?').map_or("", |(_, q)| q);
        let found = url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == name);
        return Some(found.map(|(_, v)| v.into_owned()).unwrap_or_default());
    }
    let path = tag.strip_prefix("body.")?;
    let json = serde_json::from_slice::<Value>(&r.body).unwrap_or_default();
    Some(match path.split('.').try_fold(&json, |v, k| v.get(k)) {
        Some(Value::String(s)) => s.clone(),
        None | Some(Value::Null) => String::new(),
        Some(v) => v.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn got(target: &str, body: &str) -> Received {
        Received {
            method: "POST".into(),
            target: target.into(),
            headers: vec![],
            body: body.as_bytes().to_vec(),
            truncated: false,
            at: chrono::Local::now(),
        }
    }

    #[test]
    fn echoes_meta_query_challenge() {
        let r = got("/hook?hub.mode=subscribe&hub.challenge=1158201444", "");
        assert_eq!(fill("{{ query.hub.challenge }}", &r), "1158201444");
    }

    #[test]
    fn echoes_nested_body_fields() {
        let r = got("/", r#"{"challenge":"abc","data":{"id":42,"ok":true}}"#);
        assert_eq!(
            fill(r#"{"c":"{{body.challenge}}","id":{{body.data.id}}}"#, &r),
            r#"{"c":"abc","id":42}"#
        );
        assert_eq!(fill("{{body.data.ok}}", &r), "true");
    }

    #[test]
    fn missing_is_empty_and_unknown_stays() {
        let r = got("/", "not json");
        assert_eq!(fill("[{{body.x}}][{{query.y}}]", &r), "[][]");
        assert_eq!(fill("{{ VAR }} and {{ open", &r), "{{ VAR }} and {{ open");
    }
}
