// Merges a whole Limusic version onto Topify. Both Limusic trees are rebranded first, so the name is
// not a difference, and the merge works on git objects alone: nobody's working tree is touched.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const MAX_OUTPUT = 512 * 1024 * 1024;
const FILES_PER_CALL = 100;
const IDENTITY = {
	GIT_AUTHOR_NAME: 'weekly-upstream',
	GIT_AUTHOR_EMAIL: 'weekly-upstream@example.invalid',
	GIT_COMMITTER_NAME: 'weekly-upstream',
	GIT_COMMITTER_EMAIL: 'weekly-upstream@example.invalid'
};

export function runner(repo, env = {}) {
	return (args, { input, okStatuses = [0] } = {}) => {
		try {
			return execFileSync('git', ['-C', repo, '-c', 'core.autocrlf=false', '-c', 'core.longpaths=true', ...args], {
				env: { ...process.env, ...IDENTITY, ...env },
				input,
				encoding: 'utf8',
				maxBuffer: MAX_OUTPUT
			});
		} catch (error) {
			if (okStatuses.includes(error.status)) return error.stdout;
			throw error;
		}
	};
}

const chunks = (list, size) =>
	Array.from({ length: Math.ceil(list.length / size) }, (_, i) => list.slice(i * size, (i + 1) * size));

const swapName = (text) => text.replaceAll('LIMUSIC', 'TOPIFY').replaceAll('Limusic', 'Topify').replaceAll('limusic', 'topify');
const latin = (text) => Buffer.from(text, 'utf8').toString('latin1');

/** Where Topify left Limusic's name on purpose, such as the lyrics service: whole lines by file, and identifiers. */
function keptNames(git, ours) {
	const linesWith = (name) => {
		const byPath = new Map();
		for (const hit of git(['grep', '-IizF', name, ours], { okStatuses: [0, 1] }).split('\n').filter(Boolean)) {
			const [where, line] = hit.split('\0');
			const path = where.slice(ours.length + 1);
			if (!byPath.has(path)) byPath.set(path, new Set());
			byPath.get(path).add(latin(line).replace(/\r$/, ''));
		}
		return byPath;
	};
	const wordsOf = (byPath, pattern) => new Set([...byPath.values()].flatMap((lines) => [...lines].flatMap((line) => line.match(pattern) ?? [])));
	const [old, changed] = [linesWith('limusic'), linesWith('topify')];
	const changedWords = wordsOf(changed, /\w*topify\w*/gi);
	const words = [...wordsOf(old, /\w*limusic\w*/gi)].filter((word) => !/^limusic$/i.test(word) && !changedWords.has(swapName(word)));
	return { old, changed, words: new Set(words) };
}

/** The rebranded text with the old name back wherever Topify has it. Rebranding never adds or removes a line. */
function restoreNames(path, original, rebranded, { old, changed, words }) {
	const before = original.split('\n');
	return rebranded.split('\n').map((line, i) => {
		if (line === before[i]) return line;
		const [was, now] = [before[i], line].map((text) => text.replace(/\r$/, ''));
		if (old.get(path)?.has(was) && !changed.get(path)?.has(now)) return before[i];
		return (before[i].match(/\w*limusic\w*/gi) ?? [])
			.filter((word) => words.has(word))
			.reduce((text, word) => text.replace(new RegExp(`\\b${swapName(word)}\\b`, 'g'), word), line);
	}).join('\n');
}

/**
 * A commit without parents whose tree is `ref`'s with the name changed in every text file, except
 * where `ours` still has the old one.
 */
export function rebrandedCommit(repo, ref, rebrandScript, renamePath = (path) => path, ours = null) {
	const work = mkdtempSync(join(tmpdir(), 'rebrand-'));
	try {
		const git = runner(repo, { GIT_INDEX_FILE: join(work, 'index') });
		git(['read-tree', ref]);
		// -I leaves binaries out; status 1 is "nothing matches".
		const named = git(['grep', '-IilzF', '--cached', 'limusic'], { okStatuses: [0, 1] }).split('\0').filter(Boolean);
		const files = join(work, 'files');
		git(['checkout-index', '-z', '--stdin', `--prefix=${files.replaceAll('\\', '/')}/`], { input: named.join('\0') });
		const read = (path) => readFileSync(join(files, path), 'latin1');
		const originals = ours ? named.map(read) : [];
		for (const paths of chunks(named, FILES_PER_CALL))
			execFileSync('perl', [resolve(rebrandScript), ...paths], { cwd: files });
		if (ours) {
			const kept = keptNames(git, ours);
			named.forEach((path, i) => writeFileSync(join(files, path), restoreNames(renamePath(path), originals[i], read(path), kept), 'latin1'));
		}
		if (named.length) {
			const modes = new Map(
				git(['ls-files', '-sz']).split('\0').filter(Boolean).map((line) => {
					const [info, path] = line.split('\t');
					return [path, info.split(' ')[0]];
				})
			);
			const blobs = git(['hash-object', '-w', '--no-filters', '--stdin-paths'], {
				input: named.map((path) => `${join(files, path).replaceAll('\\', '/')}\n`).join('')
			}).trim().split('\n');
			git(['update-index', '-z', '--index-info'], {
				input: named.map((path, i) => `${modes.get(path)} ${blobs[i]}\t${path}\0`).join('')
			});
		}
		const moves = git(['ls-files', '-sz']).split('\0').filter(Boolean).flatMap((line) => {
			const [info, path] = line.split('\t');
			const [mode, blob] = info.split(' ');
			const target = renamePath(path);
			return target === path ? [] : [`0 ${'0'.repeat(40)}\t${path}\0${mode} ${blob}\t${target}\0`];
		});
		if (moves.length) git(['update-index', '-z', '--index-info'], { input: moves.join('') });
		return git(['commit-tree', git(['write-tree']).trim(), '-m', `rebranded ${ref}`]).trim();
	} finally {
		rmSync(work, { recursive: true, force: true, maxRetries: 5 });
	}
}

/** The conflicts in `git merge-tree -z` output: after the file list, `<n> <paths> <type> <message>`. */
function parseConflicts(output) {
	const fields = output.slice(output.indexOf('\0\0') + 2).split('\0');
	const conflicts = [];
	for (let i = 0; i < fields.length - 1; ) {
		const count = Number(fields[i]);
		const type = fields[i + 1 + count];
		const kind = /^CONFLICT \((.+)\)$/.exec(type)?.[1];
		if (kind) conflicts.push({ path: fields[i + 1], kind: kind === 'contents' ? 'content' : kind });
		i += count + 3;
	}
	return conflicts;
}

/** Topify (`ours`) with everything Limusic changed from `base` to `theirs`. */
export function mergeVersion({ repo, base, theirs, ours, rebrandScript, renamePath }) {
	const git = runner(repo);
	// A hotfix can be cut beside a base that is ahead of it. Compared with that base itself, it would
	// take back everything it lacks.
	const shared = git(['merge-base', base, theirs]).trim();
	const root = rebrandedCommit(repo, shared, rebrandScript, renamePath, ours);
	const onRoot = (ref) => git(['commit-tree', `${ref}^{tree}`, '-p', root, '-m', 'side']).trim();
	const sides = { base: root, theirs: onRoot(rebrandedCommit(repo, theirs, rebrandScript, renamePath, ours)), ours: onRoot(ours) };
	const output = git(['merge-tree', '--write-tree', '-z', '--messages', sides.ours, sides.theirs], {
		okStatuses: [0, 1]
	});
	return { tree: output.slice(0, output.indexOf('\0')), conflicts: parseConflicts(output), sides };
}
