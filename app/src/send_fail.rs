//! The response panel when a send got no answer. Cause first: what went
//! wrong in plain words, the facts behind it (files, address), the fix and a
//! retry; below a rule, the engine's log up to where it stopped
//! (`sent::render`), as evidence.

use gpui_kit::component::{button::Button, h_flex, v_flex, ActiveTheme as _, Sizable as _};
use gpui_kit::*;
use yuki_core::SendFailure;

use crate::editor::RequestEditor;
use crate::{OpenSettings, Send};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cause {
    ClientCert,
    ServerCert,
    Host,
    Connect,
    Timeout,
    Url,
    Cancelled,
    Other,
}

/// ponytail: matches the engine's English messages (yuki-http `fmt.rs`,
/// `client_cert.rs`); a wording it doesn't know falls to `Other`.
pub fn cause(message: &str) -> Cause {
    let m = message.to_ascii_lowercase();
    let has = |s: &str| m.contains(s);
    if has("client certificate") {
        Cause::ClientCert
    } else if has("invalid peer certificate") || has("not trusted") || has("verify failed") {
        Cause::ServerCert
    } else if has("could not resolve host") {
        Cause::Host
    } else if has("timed out") {
        Cause::Timeout
    } else if has("could not connect") {
        Cause::Connect
    } else if has("invalid url") || has("could not build request") || has("relative url") {
        Cause::Url
    } else if has("cancelled") {
        Cause::Cancelled
    } else {
        Cause::Other
    }
}

/// The facts under the headline (mono): the certificate files, or the
/// engine's reason without its "Could not connect to x:" lead.
fn detail(c: Cause, f: &SendFailure) -> Option<String> {
    let reason = || f.message.rsplit(": ").next().map(str::to_string);
    match c {
        Cause::ClientCert => (f.events.iter())
            .find(|e| e.kind == "cert")
            .and_then(|e| e.text.strip_prefix("client certificate "))
            .map(str::to_string)
            .or_else(|| {
                let m = &f.message;
                Some(
                    m.strip_prefix("client certificate: ")
                        .unwrap_or(m)
                        .to_string(),
                )
            }),
        Cause::Timeout | Cause::Cancelled => None,
        Cause::Other => Some(f.message.clone()),
        _ => reason(),
    }
}

/// `host:port` of the URL that would have gone out.
fn address(url: &str) -> Option<String> {
    let u = reqwest::Url::parse(url).ok()?;
    Some(format!("{}:{}", u.host_str()?, u.port_or_known_default()?))
}

fn headline(c: Cause, f: &SendFailure, url: Option<&str>) -> String {
    let addr = url.and_then(address);
    match c {
        Cause::ClientCert if f.message.contains("doesn't match") => {
            t!("the key doesn't match the certificate").into_owned()
        }
        Cause::ClientCert => t!("the client certificate didn't load").into_owned(),
        Cause::ServerCert => t!("the server's certificate isn't trusted").into_owned(),
        Cause::Host => {
            match url.and_then(|u| Some(reqwest::Url::parse(u).ok()?.host_str()?.to_string())) {
                Some(host) => t!("host not found: %{host}", host = host).into_owned(),
                None => t!("host not found").into_owned(),
            }
        }
        Cause::Connect => match addr {
            Some(addr) => t!("nothing answered at %{addr}", addr = addr).into_owned(),
            None => t!("nothing answered").into_owned(),
        },
        Cause::Timeout => t!("no answer in time").into_owned(),
        Cause::Url => t!("invalid URL").into_owned(),
        Cause::Cancelled => t!("cancelled").into_owned(),
        Cause::Other => t!("not sent").into_owned(),
    }
}

pub fn render(
    editor: &RequestEditor,
    f: &SendFailure,
    cx: &mut Context<RequestEditor>,
) -> AnyElement {
    let c = cause(&f.message);
    let url = editor.sent.as_ref().map(|r| r.url.as_str());
    let theme = cx.theme();
    let fix = matches!(c, Cause::ClientCert | Cause::ServerCert).then(|| {
        Button::new("fail-fix")
            .xsmall()
            .outline()
            .label(t!("certificates ⌘,").into_owned())
            .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx))
    });
    let retry = Button::new("fail-retry")
        .xsmall()
        .outline()
        .label(t!("send again ⌘↵").into_owned())
        .on_click(|_, window, cx| window.dispatch_action(Box::new(Send), cx));
    let head = v_flex()
        .px_4()
        .pt_4()
        .pb_3()
        .gap_1()
        .child(
            div()
                .text_base()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(headline(c, f, url)),
        )
        .children(detail(c, f).map(|d| {
            div()
                .text_xs()
                .font_family(theme.mono_font_family.clone())
                .text_color(theme.muted_foreground)
                .child(d)
        }))
        .child(h_flex().pt_2().gap_2().children(fix).child(retry));
    let border = theme.border;
    let log = crate::sent::render(
        &f.events,
        editor.sent.as_ref(),
        editor.reveal_tokens,
        &editor.timeline_focus,
        cx,
    );
    v_flex()
        .size_full()
        .child(head)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .border_t_1()
                .border_color(border)
                .child(log),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{address, cause, detail, Cause};
    use yuki_core::{SendFailure, TimelineEvent};

    #[test]
    fn engine_messages_map_to_causes() {
        let cases = [
            (
                "client certificate: the key doesn't match the certificate",
                Cause::ClientCert,
            ),
            (
                "Could not connect to h.com: invalid peer certificate: UnknownIssuer",
                Cause::ServerCert,
            ),
            (
                "Could not resolve host h.invalid: failed to lookup address",
                Cause::Host,
            ),
            (
                "Could not connect to 127.0.0.1: Connection refused (os error 61)",
                Cause::Connect,
            ),
            ("Request timed out", Cause::Timeout),
            ("Invalid URL: relative URL without a base", Cause::Url),
            ("Request cancelled", Cause::Cancelled),
            ("something new", Cause::Other),
        ];
        for (msg, want) in cases {
            assert_eq!(cause(msg), want, "{msg}");
        }
    }

    #[test]
    fn detail_names_the_files_or_the_reason() {
        let fail = |message: &str, events: Vec<TimelineEvent>| SendFailure {
            message: message.into(),
            events,
            request: None,
        };
        let cert = TimelineEvent {
            at_ms: 0.,
            kind: "cert".into(),
            text: "client certificate a.crt + b.key".into(),
        };
        let mismatch = fail("client certificate: the key doesn't match", vec![cert]);
        assert_eq!(
            detail(Cause::ClientCert, &mismatch).unwrap(),
            "a.crt + b.key"
        );
        // Unreadable file: no event yet, the message names it.
        let missing = fail("client certificate: /x/a.crt: No such file", vec![]);
        assert_eq!(
            detail(Cause::ClientCert, &missing).unwrap(),
            "/x/a.crt: No such file"
        );
        let refused = fail(
            "Could not connect to h: Connection refused (os error 61)",
            vec![],
        );
        assert_eq!(
            detail(Cause::Connect, &refused).unwrap(),
            "Connection refused (os error 61)"
        );
        assert_eq!(address("http://localhost:9/x").unwrap(), "localhost:9");
        assert_eq!(address("https://h.com/x").unwrap(), "h.com:443");
    }
}
