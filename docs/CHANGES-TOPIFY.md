# Removed and changed features (vs. Limusic 1.5.0-rc.3)

- Lyrics provider "Topify Lyrics" (the original author's lyrics service): lyrics, background rechecks and hints. The other eight providers stay; lyrics cached from it are dropped once, so those songs ask the others.
- Duet layout in lyrics (a second singer's lines on the opposite side): only the removed service sent singer (`agent`) data, so no lyric has it now.
- Lyric editor and submitting lyrics, including "Save as LRC file" for your own lyric.
- Votes, reports, review queue and moderation.
- Account linking (Discord/GitHub) for lyrics, the anonymous contributor account and the Contributing tab in Settings.
- Notes from reviewers on your lyrics.
- Team and leaderboard pages, in the app and on the website.
- Device link (pairing with the original author's phone app over their sync server): the Devices tab in Settings; a saved pairing is deleted at startup.
- The phone as a remote for this desktop: its play/pause, skips, seeks, volume and queue edits.
- Continue here, both ways: moving what plays from the phone to this desktop, or from here to the phone.
- The device picker ("Play on") in the player bar, and the player bar, queue panel and OS media widget showing and controlling the phone's playback while it plays.
- Listen Together: off until a Topify server exists
- Icons: the whole app uses Lucide instead of Hugeicons, with the same icons in the same places; the 15-second skip icons and the follow icon on an artist card are kept.

# Upstream fixes

`.github/workflows/upstream-sync.yml` cherry-picks Limusic's bug fixes every six hours into one pull request (`upstream/fixes-<date>`) and keeps one issue, labelled `upstream`, with the fixes that conflicted and upstream's open bugs. A fix that touches only something removed above is reported as not applicable: when another area goes, add its paths to `REMOVED_AREAS` in `scripts/upstream-sync.sh`. To turn a fix down for good, add it to `.github/upstream-skip.txt` with the reason.
