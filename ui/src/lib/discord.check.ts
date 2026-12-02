// Self-check for the Discord card helpers in `discord.ts` that the settings preview draws from. Run
// with `pnpm test`, or alone:
//
//     node --experimental-strip-types ui/src/lib/discord.check.ts
//
// The badge cases are the ones `discord.rs` tests on the payload it sends, so the preview and the
// real card answer the same way.
import {
	BADGE_URL,
	DISCORD_DEFAULTS,
	cardBadge,
	parseDiscordConfig,
	serializeDiscordConfig,
	type PreviewTrack
} from './discord.ts';

function ok(cond: unknown, msg: string): asserts cond {
	if (!cond) throw new Error(msg);
}

// --- the stored badge: the old `badge` switch, then `badge_kind` beside it ---
const kind = (json: string | undefined) => parseDiscordConfig(json).badge_kind;
ok(kind('{"badge":true}') === 'topify', 'a stored true is the Topify badge');
ok(kind('{"badge":false}') === 'off', 'a stored false is off');
ok(parseDiscordConfig('{"badge":false,"line2":"album"}').line2 === 'album', 'the rest of the blob survives the old badge');
ok(kind('{"badge":true,"badge_kind":"artist"}') === 'artist', 'badge_kind wins');
ok(kind('{"badge":false,"badge_kind":"topify"}') === 'topify', 'badge_kind wins over a false switch too');
ok(kind('{"badge":true,"badge_kind":"off"}') === 'off', 'badge_kind off wins over a true switch');
ok(kind('{"line1":"album"}') === 'topify', 'no badge stored is the default');
ok(kind(undefined) === 'topify', 'no blob is the default');
ok(kind('null') === 'topify', 'a null blob is the default');
ok(kind('{oops') === 'topify', 'a bad blob is the default');
ok(DISCORD_DEFAULTS.badge_kind === 'topify', 'the default draws the Topify badge');
ok(!('badge' in parseDiscordConfig('{"badge":false}')), 'the old switch is not kept in the config');

// --- what gets stored: the kind, plus the old switch for builds from before it ---
for (const k of ['topify', 'artist', 'off']) {
	const blob = JSON.parse(serializeDiscordConfig({ ...DISCORD_DEFAULTS, badge_kind: k }));
	ok(typeof blob.badge === 'boolean', `${k}: an older build still finds a bool badge`);
	ok(blob.badge === (k !== 'off'), `${k}: the old switch is on unless the badge is off`);
	ok(blob.badge_kind === k, `${k}: the kind is stored`);
	ok(kind(serializeDiscordConfig({ ...DISCORD_DEFAULTS, badge_kind: k })) === k, `${k}: survives a round trip`);
}
ok(
	JSON.stringify(parseDiscordConfig(serializeDiscordConfig(DISCORD_DEFAULTS))) === JSON.stringify(DISCORD_DEFAULTS),
	'a saved default config reads back as the default (the tab compares them for its reset button)'
);

// --- what sits in the artwork's corner ---
const AVATAR = 'https://yt3.googleusercontent.com/face=w120-h120-p-l90-rj';
const track: PreviewTrack = {
	videoId: 'vid',
	title: 'Tell Ur Girlfriend',
	artists: 'Lay Bankz & Friend',
	artistId: 'UCartist',
	artistName: 'Lay Bankz'
};
const mode = (badge_kind: string, rest: Partial<typeof DISCORD_DEFAULTS> = {}) => ({ ...DISCORD_DEFAULTS, ...rest, badge_kind });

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
