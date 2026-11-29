// Self-check for the feature switches in `features.ts` and the invite gate in `invite.ts`. There is
// no test runner in `ui/` and this doesn't warrant adding one, node 22 runs TypeScript directly:
//
//     node --experimental-strip-types ui/src/lib/features.check.ts
//
// Prints "ok" and exits 0, or throws on the first broken invariant. Not imported by the app.
import { FEATURES } from './features.ts';
import { joinInvite } from './invite.ts';

function ok(cond: boolean, what: string): void {
	if (!cond) throw new Error(`FAIL: ${what}`);
}

const joins: { server: string; code: string }[] = [];
const join = async (invite: { server: string; code: string }) => {
	joins.push(invite);
};

// --- off until Topify has a server --------------------------------------------------------------
ok(FEATURES.listenTogether === false, 'Listen Together is off until Topify has a server');
ok((await joinInvite('ABC123', join)) === 'unavailable', 'a pasted invite is unavailable');
ok((await joinInvite('ABC123@my.host', join)) === 'unavailable', 'a self-hosted one too');
ok(joins.length === 0, 'and neither reaches the join API');

// --- switched on, the same handler still joins --------------------------------------------------
ok((await joinInvite('   ', join, true)) === 'invalid', 'a blank invite is not one');
ok(joins.length === 0, 'and is not sent');
ok((await joinInvite('abc123@my.host', join, true)) === 'joining', 'a real invite is sent');
ok(
	joins.length === 1 && joins[0].code === 'ABC123' && joins[0].server === 'wss://my.host/ws',
	'with its code and server parsed'
);

console.log('ok');
