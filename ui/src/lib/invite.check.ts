// Self-check for Listen Together invites (`invite.ts`), run by `pnpm test`:
//
//     node --experimental-strip-types ui/src/lib/invite.check.ts
//
// Topify for Android mints and reads the same invites, so the default server stays a bare code.
import { DEFAULT_SERVER, makeInvite, parseInvite } from './invite.ts';

function ok(cond: boolean, what: string): void {
	if (!cond) throw new Error(`FAIL: ${what}`);
}

ok(DEFAULT_SERVER === 'wss://sync.topify.kreskon.com/ws', "the default is Topify's own relay");
ok(makeInvite('', 'ABC123') === 'ABC123', 'the default server, saved as empty, is a bare code');
ok(makeInvite(DEFAULT_SERVER, 'ABC123') === 'ABC123', 'and so is the default spelled out');
ok(makeInvite('wss://my.host/ws', 'ABC123') === 'ABC123@my.host', 'another server rides along');

const bare = parseInvite('abc123');
ok(bare?.server === '' && bare.code === 'ABC123', 'a bare code means the default');
const named = parseInvite('ABC123@sync.topify.kreskon.com');
ok(named?.server === '' && named.code === 'ABC123', 'the default host named is still the default');
const other = parseInvite('abc123@my.host');
ok(other?.server === 'wss://my.host/ws' && other.code === 'ABC123', 'a self-hosted invite keeps its server');

console.log('ok');
