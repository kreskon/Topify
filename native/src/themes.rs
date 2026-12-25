//! Themes of the user's own: up to five named looks, each a preset and the custom layer over it
//! (`theme::Custom`). The one in use follows every change made in Settings; the file a theme is
//! shared as is Topify's `.topify-theme`, read and written by the versions before this one too.

use serde_json::{json, Value};
use topify_core::db::Db;

use crate::theme::{self, Custom};

/// The list, as JSON: `{active, themes: [{id, …the file's fields}]}`.
pub const KEY: &str = "native_user_themes";
pub const LIMIT: usize = 5;
pub const NAME_MAX: usize = 40;
/// The largest file read. A real one is a few hundred bytes.
const FILE_MAX: usize = 65_536;
const VERSION: u64 = 2;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserTheme {
    pub id: String,
    /// Empty reads as "My theme", in the app's language.
    pub name: String,
    pub base: String,
    pub look: Custom,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Store {
    pub active: Option<String>,
    pub themes: Vec<UserTheme>,
}

impl Store {
    pub fn active(&self) -> Option<&UserTheme> {
        let id = self.active.as_ref()?;
        self.themes.iter().find(|t| t.id == *id)
    }
}

/// Why a file was refused: the end of `settings.themes.import_error_<…>`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refused {
    TooBig,
    NotJson,
    Version,
    Invalid,
    Limit,
}

impl Refused {
    pub fn key(self) -> &'static str {
        match self {
            Refused::TooBig => "settings.themes.import_error_too_big",
            Refused::NotJson => "settings.themes.import_error_not_json",
            Refused::Version => "settings.themes.import_error_version",
            Refused::Invalid => "settings.themes.import_error_invalid",
            Refused::Limit => "settings.themes.import_error_limit",
        }
    }
}

/// A theme's fields as the file has them. Faces are the CSS stacks the first versions wrote.
fn fields(t: &UserTheme) -> Value {
    let css = |f: &Option<String>| f.as_deref().and_then(theme::face_css);
    json!({
        "name": t.name,
        "base": t.base,
        "accent": t.look.accent,
        "background": t.look.background,
        "hue": t.look.hue,
        "radius": t.look.radius,
        "fontSans": css(&t.look.sans),
        "fontHeading": css(&t.look.heading),
    })
}

/// A number that is absent or null (`None`), or in `range`. `Err` for anything else.
fn number(v: &Value, range: std::ops::RangeInclusive<f64>) -> Result<Option<f32>, ()> {
    match v {
        Value::Null => Ok(None),
        v => match v.as_f64() {
            Some(n) if range.contains(&n) => Ok(Some(n as f32)),
            _ => Err(()),
        },
    }
}

/// A theme from its fields, checked: `None` when any is not what the app could have written.
fn read(v: &Value, id: String) -> Option<UserTheme> {
    let name = v["name"].as_str()?.trim();
    let base = v["base"].as_str().filter(|b| theme::known(b).is_some())?;
    let hex = |v: &Value| match v {
        Value::Null => Some(None),
        v => v.as_str().filter(|h| theme::parse_hex(h).is_some()).map(|h| Some(h.to_lowercase())),
    };
    let font = |v: &Value| match v {
        Value::Null => Some(None),
        // A face this app does not bundle follows the preset's: the file still opens.
        v => v.as_str().map(|css| theme::face(css).map(str::to_owned)),
    };
    (name.chars().count() <= NAME_MAX).then_some(())?;
    Some(UserTheme {
        id,
        name: name.to_owned(),
        base: base.to_owned(),
        look: Custom {
            accent: hex(&v["accent"])?,
            background: hex(&v["background"])?,
            hue: number(&v["hue"], 0.0..=360.).ok()?,
            radius: number(&v["radius"], 0.0..=2.).ok()?.map(|r| r.min(1.5)),
            sans: font(&v["fontSans"])?,
            heading: font(&v["fontHeading"])?,
        },
    })
}

/// The file `t` is shared as.
pub fn export(t: &UserTheme) -> String {
    let mut out = fields(t);
    out["version"] = json!(VERSION);
    serde_json::to_string_pretty(&out).expect("plain JSON")
}

/// A shared file's text into `store`, under `id`. Nothing is changed when it is refused.
pub fn import(store: &Store, text: &str, id: String) -> Result<Store, Refused> {
    if text.len() > FILE_MAX {
        return Err(Refused::TooBig);
    }
    let v: Value = serde_json::from_str(text).map_err(|_| Refused::NotJson)?;
    if !v.is_object() {
        return Err(Refused::Invalid);
    }
    if !matches!(v["version"].as_u64(), Some(1..=VERSION)) {
        return Err(Refused::Version);
    }
    add(store, read(&v, id).ok_or(Refused::Invalid)?).ok_or(Refused::Limit)
}

/// `t` at the end of the list and in use, or `None` when the list is full.
pub fn add(store: &Store, t: UserTheme) -> Option<Store> {
    (store.themes.len() < LIMIT).then(|| Store {
        active: Some(t.id.clone()),
        themes: store.themes.iter().cloned().chain([t]).collect(),
    })
}

pub fn remove(store: &Store, id: &str) -> Store {
    Store {
        active: store.active.clone().filter(|a| a != id),
        themes: store.themes.iter().filter(|t| t.id != id).cloned().collect(),
    }
}

/// The theme `id` changed by `f`.
fn change(store: &Store, id: &str, f: impl Fn(UserTheme) -> UserTheme) -> Store {
    let edit = |t: &UserTheme| if t.id == id { f(t.clone()) } else { t.clone() };
    Store { active: store.active.clone(), themes: store.themes.iter().map(edit).collect() }
}

pub fn rename(store: &Store, id: &str, name: &str) -> Store {
    let name: String = name.trim().chars().take(NAME_MAX).collect();
    change(store, id, |t| UserTheme { name: name.clone(), ..t })
}

pub fn load(db: &Db) -> Store {
    let Some(raw) = db.get_setting(KEY) else { return Store::default() };
    let v: Value = serde_json::from_str(&raw).unwrap_or_else(|e| {
        tracing::warn!("the saved themes do not read: {e}");
        Value::Null
    });
    let rows = v["themes"].as_array().map(Vec::as_slice).unwrap_or_default();
    let themes: Vec<UserTheme> = rows
        .iter()
        .filter_map(|r| {
            let t = read(r, r["id"].as_str()?.to_owned())?;
            // A face of the user's own is kept by its name, beside the stack a file would have.
            let own = |k: &str, f: Option<String>| r[k].as_str().map(str::to_owned).or(f);
            let look = Custom {
                sans: own("sans", t.look.sans.clone()),
                heading: own("heading", t.look.heading.clone()),
                ..t.look.clone()
            };
            Some(UserTheme { look, ..t })
        })
        .take(LIMIT)
        .collect();
    let active = v["active"].as_str().filter(|a| themes.iter().any(|t| t.id == *a));
    Store { active: active.map(str::to_owned), themes }
}

pub fn save(db: &Db, store: &Store) {
    let rows: Vec<Value> = store
        .themes
        .iter()
        .map(|t| {
            let mut row = fields(t);
            row["id"] = json!(t.id);
            row["sans"] = json!(t.look.sans);
            row["heading"] = json!(t.look.heading);
            row
        })
        .collect();
    db.set_setting(KEY, &json!({ "active": store.active, "themes": rows }).to_string());
}

/// Draw the app in `base` with `look` over it, from the next `theme::apply_saved`.
pub fn wear(db: &Db, base: &str, look: &Custom) {
    let text = |v: &Option<String>| v.clone().unwrap_or_default();
    let num = |v: Option<f32>| v.map(|n| n.to_string()).unwrap_or_default();
    db.set_setting(theme::THEME_KEY, base);
    db.set_setting(theme::ACCENT_KEY, &text(&look.accent));
    db.set_setting(theme::BACKGROUND_KEY, &text(&look.background));
    db.set_setting(theme::HUE_KEY, &num(look.hue));
    db.set_setting(theme::RADIUS_KEY, &num(look.radius));
    db.set_setting(theme::SANS_KEY, &text(&look.sans));
    db.set_setting(theme::HEADING_KEY, &text(&look.heading));
}

/// The look on screen kept in the theme in use, after a change to it. Nothing when none is.
pub fn follow(db: &Db) {
    let store = load(db);
    let Some(id) = store.active.clone() else { return };
    let base = db.get_setting(theme::THEME_KEY).unwrap_or_else(|| "default".into());
    let look = Custom::load(db);
    let next = change(&store, &id, |t| UserTheme { base: base.clone(), look: look.clone(), ..t });
    if next != store {
        save(db, &next);
    }
}

/// An id no theme has: the time it was made.
pub fn new_id() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    format!("t{}", now.map_or(0, |d| d.as_nanos()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn named(id: &str) -> UserTheme {
        UserTheme {
            id: id.into(),
            name: "Night".into(),
            base: "amoled".into(),
            look: Custom {
                accent: Some("#ff54a5".into()),
                radius: Some(0.75),
                sans: Some("Inter".into()),
                ..Default::default()
            },
        }
    }

    #[test]
    fn a_shared_file_opens_as_the_same_look() {
        let store = import(&Store::default(), &export(&named("a")), "b".into()).unwrap();
        assert_eq!(store.active(), Some(&named("b")));
    }

    #[test]
    fn a_file_from_the_last_version_opens() {
        let text = r##"{"version":2,"name":" Dusk ","base":"default","accent":"#FF0000","hue":null,
            "background":"#101010","radius":null,"fontSans":"'Onest Variable', sans-serif",
            "fontHeading":null,"advanced":null}"##;
        let store = import(&Store::default(), text, "x".into()).unwrap();
        let t = store.active().unwrap();
        assert_eq!((t.name.as_str(), t.look.accent.as_deref()), ("Dusk", Some("#ff0000")));
        assert_eq!(t.look.background.as_deref(), Some("#101010"));
        assert_eq!(t.look.sans.as_deref(), Some("Onest"));
    }

    #[test]
    fn a_bad_file_says_why() {
        let try_ = |text: &str| import(&Store::default(), text, "x".into()).unwrap_err();
        assert_eq!(try_("nope"), Refused::NotJson);
        assert_eq!(try_("[]"), Refused::Invalid);
        assert_eq!(try_(r#"{"version":3}"#), Refused::Version);
        assert_eq!(try_(r#"{"version":1,"name":"a","base":"gone"}"#), Refused::Invalid);
        assert_eq!(
            try_(r#"{"version":1,"name":"a","base":"default","hue":900}"#),
            Refused::Invalid
        );
        assert_eq!(try_(&" ".repeat(FILE_MAX + 1)), Refused::TooBig);
        let full = (0..LIMIT)
            .fold(Store::default(), |s, i| add(&s, named(&i.to_string())).expect("room for it"));
        assert_eq!(import(&full, &export(&named("a")), "x".into()), Err(Refused::Limit));
    }

    #[test]
    fn the_theme_in_use_follows_a_change_and_the_rest_stay() {
        let db = Db::open(Path::new(":memory:")).unwrap();
        let store = add(&add(&Store::default(), named("a")).unwrap(), named("b")).unwrap();
        save(&db, &store);
        assert_eq!(load(&db), store);
        wear(&db, "default", &Custom { hue: Some(200.), ..Default::default() });
        follow(&db);
        let now = load(&db);
        assert_eq!(now.active().unwrap().base, "default");
        assert_eq!(now.active().unwrap().look.hue, Some(200.));
        assert_eq!(now.themes[0], named("a"));
        let gone = remove(&now, "b");
        assert_eq!((gone.active, gone.themes.len()), (None, 1));
    }
}
