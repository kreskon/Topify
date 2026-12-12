// Self-check for Listen Together invites and room links (`invite.ts`), run by `pnpm test`:
//
//     node --experimental-strip-types ui/src/lib/invite.check.ts
//
// Topify for Android mints and reads the same invites and links, so the default server stays a bare
// code and a link is `topify://listen?room=CODE&server=host`, with no server on the default.
import { DEFAULT_SERVER, makeInvite, makeInviteLink, parseInvite, parseInviteLink } from './invite.ts';

function eq(got: unknown, want: unknown, what: string): void {
	if (JSON.stringify(got) !== JSON.stringify(want))
		throw new Error(`FAIL: ${what}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
}

const room = (server: string, code: string) => ({ server, code });

// --- invites -------------------------------------------------------------------------------------
eq(DEFAULT_SERVER, 'wss://sync.topify.kreskon.com/ws', "the default is Topify's own relay");
eq(makeInvite('', 'ABC123'), 'ABC123', 'the default server, saved as empty, is a bare code');
eq(makeInvite(DEFAULT_SERVER, 'ABC123'), 'ABC123', 'and so is the default spelled out');
eq(makeInvite('wss://my.host/ws', 'ABC123'), 'ABC123@my.host', 'another server rides along');
eq(parseInvite('abc123'), room('', 'ABC123'), 'a bare code means the default');
eq(parseInvite('ABC123@sync.topify.kreskon.com'), room('', 'ABC123'), 'the default host named is the default');
eq(parseInvite('abc123@my.host'), room('wss://my.host/ws', 'ABC123'), 'a self-hosted invite keeps its server');

// --- room links ----------------------------------------------------------------------------------
eq(makeInviteLink('', 'K7QX2M'), 'topify://listen?room=K7QX2M', 'default server link has no server');
eq(makeInviteLink(DEFAULT_SERVER, 'K7QX2M'), 'topify://listen?room=K7QX2M', 'nor the default spelled out');
eq(
	makeInviteLink('wss://sync.example.com/ws', 'K7QX2M'),
	'topify://listen?room=K7QX2M&server=sync.example.com',
	'self-hosted link carries the host'
);
eq(makeInviteLink('', ''), '', 'no room, no link');

// Every server shape survives the link, in both forms.
for (const server of [
	'',
	'wss://sync.example.com/ws',
	'ws://127.0.0.1:8080/ws',
	'wss://h.example/x/y',
	'wss://h.example/proxy/ws'
]) {
	eq(parseInviteLink(makeInviteLink(server, 'K7QX2M')), room(server, 'K7QX2M'), `round trip ${server}`);
	const path = 'topify://listen/' + encodeURIComponent(makeInvite(server, 'K7QX2M'));
	eq(parseInviteLink(path), room(server, 'K7QX2M'), `path form round trip ${server}`);
}

// What Topify for Android sends.
eq(parseInviteLink('topify://listen?room=k7qx2m'), room('', 'K7QX2M'), 'android, default server');
eq(
	parseInviteLink('topify://listen?room=K7QX2M&server=sync.example.com'),
	room('wss://sync.example.com/ws', 'K7QX2M'),
	'android, self-hosted'
);
eq(
	parseInviteLink('topify://listen?server=sync.topify.kreskon.com&room=K7QX2M'),
	room('', 'K7QX2M'),
	'the default host named, in any order'
);
eq(parseInviteLink('  TOPIFY://listen/k7qx2m/ '), room('', 'K7QX2M'), 'case, trailing slash, spaces');

for (const bad of [
	'',
	'K7QX2M',
	'https://music.youtube.com/watch?v=dQw4w9WgXcQ',
	'topify://listen',
	'topify://listen?room=',
	'topify://listen?server=sync.example.com',
	'topify://other/K7QX2M',
	'topify://listen/a/b',
	'topify://listen/%E0%A4%A',
	'other://listen/K7QX2M'
])
	eq(parseInviteLink(bad), null, `not a room link: ${bad}`);

// The Join field takes a pasted link as well as a code, and never reads a URL as a code.
eq(parseInvite('topify://listen?room=K7QX2M'), room('', 'K7QX2M'), 'pasted link');
eq(parseInvite('https://music.youtube.com/'), null, 'other URL');

console.log('ok');
