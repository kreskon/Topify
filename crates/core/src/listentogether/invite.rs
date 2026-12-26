//! Invites for Listen Together rooms, as Topify for Android writes and reads them: `CODE` on the
//! default server, `CODE@host` on any other, and a room's link.

use super::DEFAULT_SERVER;

/// What an invite names: the server (empty for the built-in default) and the room code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub server: String,
    pub code: String,
}

/// The invite a guest is sent. `wss://` and a `/ws` path are implied, so the usual one stays short
/// and typable; on the default server (`server` empty) it is the bare code, so a host on the
/// default never shares a hostname.
pub fn make(server: &str, code: &str) -> String {
    if server.is_empty() || server == DEFAULT_SERVER {
        return code.to_owned();
    }
    let s = server.strip_prefix("wss://").unwrap_or(server);
    // `/ws` is dropped only when it is the whole path: `parse` adds it back only to a bare host.
    let s = match s.split_once('/') {
        Some((host, "ws")) => host,
        _ => s,
    };
    format!("{code}@{s}")
}

/// The room as a link: `topify://listen?room=<code>&server=<host>`, the scheme the installers
/// register and Topify for Android opens too. `server` is the invite's host part and is left out
/// on the default server. There is no web page in between, so it opens only where Topify is
/// installed.
pub fn make_link(server: &str, code: &str) -> String {
    if code.is_empty() {
        return String::new();
    }
    let invite = make(server, code);
    let query = |s: &str| urlencoding::encode(s).into_owned();
    match invite.rsplit_once('@') {
        Some((room, host)) => {
            format!("topify://listen?room={}&server={}", query(room), query(host))
        }
        None => format!("topify://listen?room={}", query(&invite)),
    }
}

/// The invite in a room link, or `None` for anything that is not one. The `topify://listen/<invite>`
/// path form is read as well.
pub fn parse_link(raw: &str) -> Option<Invite> {
    const SCHEME: &str = "topify://listen";
    let s = raw.trim();
    if !s.get(..SCHEME.len())?.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let rest = &s[SCHEME.len()..];
    if rest.contains('#') || rest.contains(char::is_whitespace) {
        return None;
    }
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let path = path.strip_suffix('/').unwrap_or(path);
    let decode = |s: &str| urlencoding::decode(s).ok().map(|s| s.trim().to_owned());
    let invite = if path.is_empty() {
        let param = |name: &str| {
            let found =
                query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == name);
            found.map_or(Some(String::new()), |(_, v)| decode(v))
        };
        let (room, server) = (param("room")?, param("server")?);
        if server.is_empty() {
            room
        } else {
            format!("{room}@{server}")
        }
    } else {
        decode(path.strip_prefix('/').filter(|p| !p.contains('/'))?)?
    };
    // A link inside a link is no invite, and parsing it again would recurse once per layer.
    if has_scheme(&invite) {
        return None;
    }
    parse(&invite).filter(|i| !i.code.is_empty())
}

/// What the Join field was given: a bare code (the default server), `CODE@host`, a room link, or
/// an invite from before 0.6.5 (`LMSC~<base64(server|code)>`). A pasted URL is a room link or
/// nothing: never read as a room code.
pub fn parse(raw: &str) -> Option<Invite> {
    let s = raw.trim();
    if has_scheme(s) {
        return parse_link(s);
    }
    if let Some(old) = s.strip_prefix("LMSC~") {
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD.decode(old).ok()?;
        let text = String::from_utf8(bytes).ok()?;
        let mut parts = text.split('|');
        let server = parts.next().unwrap_or_default().to_owned();
        let code = parts.next().unwrap_or_default().to_uppercase();
        return Some(Invite { server, code });
    }
    let Some(at) = s.rfind('@') else {
        return Some(Invite { server: String::new(), code: s.to_uppercase() });
    };
    let mut server = s[at + 1..].to_owned();
    if !server.starts_with("ws://") && !server.starts_with("wss://") {
        server = format!("wss://{server}");
    }
    if !server.split_once("://").is_some_and(|(_, rest)| rest.contains('/')) {
        server.push_str("/ws");
    }
    // Spelled out, the default is still the default.
    if server == DEFAULT_SERVER {
        server.clear();
    }
    Some(Invite { server, code: s[..at].to_uppercase() })
}

/// `^[a-z][a-z0-9+.-]*://`, any case.
fn has_scheme(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once("://") else { return false };
    let mut chars = scheme.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(server: &str, code: &str) -> Option<Invite> {
        Some(Invite { server: server.into(), code: code.into() })
    }

    #[test]
    fn a_link_carries_the_host_only_off_the_default_server() {
        assert_eq!(make_link("", "K7QX2M"), "topify://listen?room=K7QX2M");
        assert_eq!(make_link(DEFAULT_SERVER, "K7QX2M"), "topify://listen?room=K7QX2M");
        assert_eq!(
            make_link("wss://sync.example.com/ws", "K7QX2M"),
            "topify://listen?room=K7QX2M&server=sync.example.com"
        );
        assert_eq!(make_link("", ""), "");
    }

    #[test]
    fn every_server_survives_a_link_in_both_forms() {
        for server in [
            "",
            "wss://sync.example.com/ws",
            "ws://127.0.0.1:8080/ws",
            "wss://h.example/x/y",
            "wss://h.example/proxy/ws",
        ] {
            let link = make_link(server, "K7QX2M");
            assert_eq!(parse_link(&link), room(server, "K7QX2M"), "{server}");
            let path = format!("topify://listen/{}", urlencoding::encode(&make(server, "K7QX2M")));
            assert_eq!(parse_link(&path), room(server, "K7QX2M"), "{server}");
        }
    }

    #[test]
    fn links_from_android_are_read() {
        assert_eq!(parse_link("topify://listen?room=k7qx2m"), room("", "K7QX2M"));
        assert_eq!(
            parse_link("topify://listen?room=K7QX2M&server=sync.example.com"),
            room("wss://sync.example.com/ws", "K7QX2M")
        );
        assert_eq!(
            parse_link("topify://listen?server=sync.topify.kreskon.com&room=K7QX2M"),
            room("", "K7QX2M")
        );
        assert_eq!(parse_link("  TOPIFY://listen/k7qx2m/ "), room("", "K7QX2M"));
    }

    #[test]
    fn anything_else_is_not_a_room_link() {
        for bad in [
            "",
            "K7QX2M",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://evil.example/listen/#K7QX2M",
            "topify://other/K7QX2M",
            "topify://listen",
            "topify://listen?room=",
            "topify://listen?server=sync.example.com",
            "topify://listenK7QX2M",
            "topify://listen/a/b",
            "topify://listen/%E0%A4%A",
            "topify://listen/topify%3A%2F%2Flisten%2FK7QX2M",
        ] {
            assert_eq!(parse_link(bad), None, "{bad}");
        }
    }

    #[test]
    fn join_field() {
        assert_eq!(parse("k7qx2m"), room("", "K7QX2M"));
        assert_eq!(parse("k7qx2m@sync.example.com"), room("wss://sync.example.com/ws", "K7QX2M"));
        assert_eq!(parse("K7QX2M@sync.topify.kreskon.com"), room("", "K7QX2M"));
        assert_eq!(parse("topify://listen?room=K7QX2M"), room("", "K7QX2M"));
        assert_eq!(parse("https://music.youtube.com/"), None);
        assert_eq!(
            parse("LMSC~d3NzOi8vaC5leGFtcGxlL3dzfGs3cXgybQ=="),
            room("wss://h.example/ws", "K7QX2M")
        );
    }
}
