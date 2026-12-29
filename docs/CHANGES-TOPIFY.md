# Removed and changed features (vs. Limusic 1.5.0-rc.3)

- Lyrics provider "Topify Lyrics" (the original author's lyrics service): lyrics, background rechecks and hints. The other eight providers stay; lyrics cached from it are dropped once, so those songs ask the others.
- Duet layout in lyrics (a second singer's lines on the opposite side): only the removed service sent singer (`agent`) data, so no lyric has it now.
- Lyric editor and submitting lyrics, including "Save as LRC file" for your own lyric.
- Votes, reports, review queue and moderation.
- Account linking (Discord/GitHub) for lyrics, the anonymous contributor account and the Contributing tab in Settings.
- Notes from reviewers on your lyrics.
- Team and leaderboard pages, in the app and on the website.
- Icons: the whole app uses Lucide instead of Hugeicons, with the same icons in the same places; the 15-second skip icons and the follow icon on an artist card are kept.
- Sync server: Topify runs its own relay at `wss://sync.topify.kreskon.com/ws` (`crates/sync-server`) instead of sync.limusic.app; Listen Together and the device link default to it, and a custom server can still be set. Room links are `topify://listen?room=CODE&server=host` (no server on the default), as in Topify for Android, with no web page in between.
- The top bar comes short (logo, back and forward; the bell, Listen Together and the account); the other icons can be added to it. The docked player bar of Limusic 2.1 has no switch: Topify's bar is always docked.
- Limusic's pull request gate, which closes a PR that names no agreed issue.

# Upstream fixes

`.github/workflows/upstream-sync.yml` cherry-picks Limusic's bug fixes every six hours into one pull request (`upstream/fixes-<date>`) and keeps one issue, labelled `upstream`, with the fixes that conflicted and upstream's open bugs. A fix that touches only something removed above is reported as not applicable: when another area goes, add its paths to `REMOVED_AREAS` in `scripts/upstream-sync.sh`. To turn a fix down for good, add it to `.github/upstream-skip.txt` with the reason.
