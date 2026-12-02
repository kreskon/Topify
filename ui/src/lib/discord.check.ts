// Self-check for the Discord card helpers in `discord.ts` that the settings preview draws from. Run
// with `pnpm test`, or alone:
//
//     node --experimental-strip-types ui/src/lib/discord.check.ts
//
// The badge cases are the ones `discord.rs` tests on the payload it sends, so the preview and the
// real card answer the same way.
import { BADGE_URL, DISCORD_DEFAULTS, cardBadge, parseDiscordConfig, type PreviewTrack } from './discord.ts';

function ok(cond: unknown, msg: string): asserts cond {
	if (!cond) throw new Error(msg);
}

// --- the stored badge: a switch before it was a choice ---
ok(parseDiscordConfig('{"badge":true}').badge === 'topify', 'a stored true is the Topify badge');
const off = parseDiscordConfig('{"badge":false,"line2":"album"}');
ok(off.badge === 'off', 'a stored false is off');
ok(off.line2 === 'album', 'the rest of the blob survives the old badge');
ok(parseDiscordConfig('{"badge":"artist"}').badge === 'artist', 'a mode is kept as it is');
ok(parseDiscordConfig('{"line1":"album"}').badge === 'topify', 'no badge stored is the default');
ok(parseDiscordConfig(undefined).badge === 'topify', 'no blob is the default');
ok(parseDiscordConfig('null').badge === 'topify', 'a null blob is the default');
ok(parseDiscordConfig('{oops').badge === 'topify', 'a bad blob is the default');
ok(DISCORD_DEFAULTS.badge === 'topify', 'the default draws the Topify badge');

// --- what sits in the artwork's corner ---
const AVATAR = 'https://yt3.googleusercontent.com/face=w120-h120-p-l90-rj';
const track: PreviewTrack = {
	videoId: 'vid',
	title: 'Tell Ur Girlfriend',
	artists: 'Lay Bankz & Friend',
	artistId: 'UCartist',
	artistName: 'Lay Bankz'
};
const mode = (badge: string, rest: Partial<typeof DISCORD_DEFAULTS> = {}) => ({ ...DISCORD_DEFAULTS, ...rest, badge });

const topify = cardBadge(mode('topify'), track, AVATAR);
ok(topify?.src === BADGE_URL && topify.title === 'Topify' && !topify.artist, 'topify ignores the avatar');
ok(cardBadge(mode('topify', { app_name: 'Tunes' }), track, null)?.title === 'Tunes', 'the badge carries the app name');

const artist = cardBadge(mode('artist'), track, AVATAR);
ok(artist?.src === AVATAR && artist.title === 'Lay Bankz' && artist.artist, 'artist shows the artist, by name');
ok(
	cardBadge(mode('artist'), { ...track, artistName: undefined }, AVATAR)?.title === 'Lay Bankz & Friend',
	'no runs: the artist line as it is'
);
ok(cardBadge(mode('artist'), track, null)?.src === BADGE_URL, 'Topify until the picture is known');
ok(cardBadge(mode('artist'), { ...track, artistId: undefined }, AVATAR)?.src === BADGE_URL, 'no artist id: Topify');
ok(cardBadge(mode('artist'), { ...track, local: true }, AVATAR)?.src === BADGE_URL, 'a local file: Topify');
ok(cardBadge(mode('off'), track, AVATAR) === null, 'off is nothing');

console.log('ok');
