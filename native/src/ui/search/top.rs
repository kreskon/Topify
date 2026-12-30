//! Search's top result: a plate with its picture, its name and what it is, Play coming in at the
//! corner under the pointer. The whole of it opens what it shows.

use gpui::{div, prelude::*, px, AnyElement, FontWeight};
use gpui_component::ActiveTheme as _;
use innertube::BrowseItem;
use topify_core::state::AppState;

use super::super::widgets::explicit_mark;
use super::super::{cards, nav, queue};
use crate::i18n::t;
use crate::model::rest;
use crate::theme;

/// The plate `w` by `h`.
pub(super) fn top_card(item: &BrowseItem, w: f32, h: f32, cx: &gpui::App) -> AnyElement {
    cards::plate(item, "search-top".into(), w, h, cx, |item, on, cx| {
        let theme = cx.theme();
        let (muted, ink) =
            (theme.muted_foreground, if on { theme.primary } else { theme.foreground });
        let (kind, line) = facts(item);
        let line = line.map_or_else(|| kind.clone(), |l| format!("{kind} • {l}"));
        div()
            .child(
                div()
                    .font_family(theme::heading())
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(28.))
                    .line_height(px(34.))
                    .truncate()
                    .text_color(ink)
                    .child(item.title.clone()),
            )
            .child(
                div()
                    .mt_1()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .text_sm()
                    .text_color(muted)
                    .when(item.explicit, |d| d.child(explicit_mark(14., muted)))
                    .child(div().min_w_0().truncate().child(line)),
            )
    })
}

/// `item` less the word that says what it is, under a heading that says so already: YouTube leads
/// an artist's line and a playlist's with it ("Playlist • Eko • 26 songs"), in its own language, so
/// it is told by how many parts there are.
pub(super) fn plain(item: &BrowseItem) -> BrowseItem {
    let least = match item.kind {
        "artist" => 2,
        "playlist" => 3,
        _ => return item.clone(),
    };
    let line = item.subtitle.as_deref().unwrap_or_default();
    let rest = line.split_once(" • ").filter(|_| line.split(" • ").count() >= least);
    match rest {
        Some((_, rest)) => BrowseItem { subtitle: Some(rest.to_owned()), ..item.clone() },
        None => item.clone(),
    }
}

/// What a top result is, and the line under its name. YouTube leads the line with the kind in its
/// own words ("EP", "Artist"), but for a song, whose line is its artists.
fn facts(item: &BrowseItem) -> (String, Option<String>) {
    let line = item.subtitle.clone().filter(|s| !s.is_empty());
    let kind = match item.kind {
        "song" if item.is_video => "player.video",
        "song" => "common.song_singular",
        "album" => "common.album_singular",
        "artist" => "common.artist_singular",
        _ => "common.playlist_singular",
    };
    let Some(l) = line.as_deref().filter(|_| item.kind != "song") else { return (t(kind), line) };
    let (first, rest) = l.split_once(" • ").map_or((l, None), |(a, b)| (a, Some(b.to_owned())));
    match first.contains(char::is_numeric) {
        true => (t(kind), line),
        false => (first.to_owned(), rest),
    }
}

/// An artist's Play, as their own page's: their songs playlist, else their top songs, from the
/// page read now (the card names neither).
pub(in crate::ui) fn play_artist(item: &BrowseItem, cx: &mut gpui::App) {
    let (id, name) = (item.id.clone(), item.title.clone());
    queue::remember_art(&name, item.thumbnail.clone(), cx);
    nav::try_run_then(
        cx,
        move |st| async move { songs_of(&st, id, name).await.map(|_| (None, ())) },
        |cx, ()| nav::open_player(cx),
    );
}

async fn songs_of(st: &std::sync::Arc<AppState>, id: String, name: String) -> Result<(), String> {
    let client = topify_core::pages::metadata_client(st)?;
    let page = st.it.artist(client, &id).await.map_err(|e| {
        tracing::warn!("could not play artist {id}: {e}");
        t("toasts.could_not_play")
    })?;
    let songs = match page.top_songs_id {
        Some(pid) => topify_core::pages::playlist(st, pid.clone(), None, None)
            .await
            .ok()
            .filter(|p| !p.items.is_empty())
            .map(|p| (p.items, Some(pid), rest(p.continuation, p.subtitle.as_deref()))),
        None => None,
    };
    let (items, source, more) = songs.unwrap_or((page.top_songs, None, None));
    if items.is_empty() {
        return Err(t("toasts.could_not_play"));
    }
    st.play_tracks(items, None, source, Some(name), false, more, None).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::detail::header_item;

    #[test]
    fn a_top_result_says_its_kind_once() {
        let top = |kind, line: &str| {
            facts(&BrowseItem { kind, subtitle: Some(line.into()), ..header_item() })
        };
        let some = |s: &str| Some(s.to_owned());
        assert_eq!(top("album", "EP • J. Cole • 2026"), ("EP".to_owned(), some("J. Cole • 2026")));
        assert_eq!(top("artist", "Artist"), ("Artist".to_owned(), None));
        assert_eq!(
            top("artist", "15M listeners"),
            (t("common.artist_singular"), some("15M listeners"))
        );
        assert_eq!(top("song", "J. Cole"), (t("common.song_singular"), some("J. Cole")));
    }

    #[test]
    fn a_card_under_its_kinds_heading_does_not_say_it_again() {
        let line = |kind, line: &str| {
            plain(&BrowseItem { kind, subtitle: Some(line.into()), ..header_item() }).subtitle
        };
        let some = |s: &str| Some(s.to_owned());
        assert_eq!(line("playlist", "Playlist • Eko • 26 songs"), some("Eko • 26 songs"));
        assert_eq!(line("playlist", "Eko • 26 songs"), some("Eko • 26 songs"));
        assert_eq!(line("artist", "Artist • 15M listeners"), some("15M listeners"));
        assert_eq!(line("artist", "15M listeners"), some("15M listeners"));
        assert_eq!(line("album", "EP • J. Cole • 2026"), some("EP • J. Cole • 2026"));
    }
}
