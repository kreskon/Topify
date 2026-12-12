// Invites for Listen Together rooms and device-link pairing codes: `CODE` on the default server,
// `CODE@host` on any other, and a room's link. Shared by the Listen Together dialog, the Open link
// handler and the Devices tab.

// An invite bundles the server + code so a guest only pastes one thing: `<code>@<host>`.
// `wss://` and the `/ws` path are implied, so the usual invite stays short and typable.
// An empty server is the built-in default, which the backend fills in, so that invite is the
// bare code: a host on the default never shares a hostname, and a guest never types one.
// The default is Topify's own relay (`DEFAULT_SERVER` in `listentogether/mod.rs`): spelled out it
// is still the default, so the invite stays the bare code Topify for Android mints and reads too.
export const DEFAULT_SERVER = 'wss://sync.topify.kreskon.com/ws';
export function makeInvite(server: string, code: string): string {
	if (!server || server === DEFAULT_SERVER) return code;
	// `/ws` is dropped only when it is the whole path: `parseInvite` adds it back only to a bare host.
	return code + '@' + server.replace(/^wss:\/\//, '').replace(/^([^/]+)\/ws$/, '$1');
}

// A room as a link: `topify://listen?room=<code>&server=<host>`, the scheme the installers
// register and Topify for Android opens too. `server` is the invite's host part and is left out on
// the default server. There is no web page in between, so the link opens only where Topify is
// installed. Upstream's `/listen/<invite>` path form is read as well.
const LINK = /^topify:\/\/listen(?:\/([^/?#\s]+))?\/?(?:\?([^#\s]*))?$/i;
export function makeInviteLink(server: string, code: string): string {
	if (!code) return '';
	const invite = makeInvite(server, code);
	const at = invite.lastIndexOf('@');
	const params = new URLSearchParams({ room: at < 0 ? invite : invite.slice(0, at) });
	if (at >= 0) params.set('server', invite.slice(at + 1));
	return 'topify://listen?' + params.toString();
}
/** The invite in a room link, or `null` for anything that is not one. */
export function parseInviteLink(raw: string): { server: string; code: string } | null {
	const m = LINK.exec(raw.trim());
	if (!m) return null;
	try {
		let invite: string;
		if (m[1]) {
			invite = decodeURIComponent(m[1]);
		} else {
			const query = new URLSearchParams(m[2] ?? '');
			const room = query.get('room')?.trim() ?? '';
			const server = query.get('server')?.trim() ?? '';
			invite = server ? room + '@' + server : room;
		}
		const parsed = parseInvite(invite);
		return parsed?.code ? parsed : null;
	} catch {
		return null;
	}
}

export function parseInvite(raw: string): { server: string; code: string } | null {
	const s = raw.trim();
	// A pasted link is a room link or nothing: never read a URL as a room code.
	if (/^[a-z][a-z0-9+.-]*:\/\//i.test(s)) return parseInviteLink(s);
	// Invites minted before 0.6.5: `LMSC~<base64(server|code)>`.
	if (s.startsWith('LMSC~')) {
		try {
			const [server, code] = atob(s.slice(5)).split('|');
			return { server: server ?? '', code: (code ?? '').toUpperCase() };
		} catch {
			return null;
		}
	}
	const at = s.lastIndexOf('@');
	// A bare room code: reuse whatever server we last connected to.
	if (at < 0) return { server: '', code: s.toUpperCase() };
	let server = s.slice(at + 1);
	if (!/^wss?:\/\//.test(server)) server = 'wss://' + server;
	if (!server.replace(/^wss?:\/\//, '').includes('/')) server += '/ws';
	if (server === DEFAULT_SERVER) server = '';
	return { server, code: s.slice(0, at).toUpperCase() };
}
