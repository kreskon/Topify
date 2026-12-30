# Removed and changed features (vs. Limusic 1.5.0-rc.3)

- Lyrics come from Limusic Lyrics (`lyrics.limusic.app`, the original author's service) as in Limusic, and the lyric editor sends to it: Topify runs no service of its own. Requests say they come from Topify. It keeps its real name everywhere (`limusic` in the code), also where the rebrand script would change it. Nobody has agreed anything with its author; if it stops answering, songs ask the other eight providers and drafts stay on the computer.
- Left out of what that service offers: votes and reports, the review queue and moderation, account linking (Discord/GitHub), the Contributing tab in Settings and the list of drafts. Texts go out under the anonymous account the service makes on the first send.
- Team and leaderboard pages, in the app and on the website.
- Icons: the whole app uses Lucide instead of Hugeicons, with the same icons in the same places; the 15-second skip icons and the follow icon on an artist card are kept.
- Sync server: Topify runs its own relay at `wss://sync.topify.kreskon.com/ws` (`crates/sync-server`) instead of sync.limusic.app; Listen Together and the device link default to it, and a custom server can still be set. Room links are `topify://listen?room=CODE&server=host` (no server on the default), as in Topify for Android, with no web page in between.
- The top bar comes short (logo, back and forward; the bell, Listen Together and the account); the other icons can be added to it. The docked player bar of Limusic 2.1 has no switch: Topify's bar is always docked.
- Limusic's pull request gate, which closes a PR that names no agreed issue.

# Upstream fixes

`.github/workflows/upstream-sync.yml` cherry-picks Limusic's bug fixes every six hours into one pull request (`upstream/fixes-<date>`) and keeps one issue, labelled `upstream`, with the fixes that conflicted and upstream's open bugs. A fix that touches only something removed above is reported as not applicable: when another area goes, add its paths to `REMOVED_AREAS` in `scripts/upstream-sync.sh`. To turn a fix down for good, add it to `.github/upstream-skip.txt` with the reason.
