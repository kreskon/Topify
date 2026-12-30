import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';

/** A repository with one commit per map of path to content; null deletes the path. */
export function repository(t, ...versions) {
	const repo = mkdtempSync(join(tmpdir(), 'merge-test-'));
	t.after(() => rmSync(repo, { recursive: true, force: true, maxRetries: 5 }));
	const git = (...args) => execFileSync('git', ['-C', repo, ...args], { encoding: 'buffer' });
	git('init', '-q');
	for (const [key, value] of [['user.name', 't'], ['user.email', 't@example.invalid'], ['core.autocrlf', 'false']])
		git('config', key, value);
	const commits = versions.map((files) => {
		for (const [path, content] of Object.entries(files)) {
			const file = join(repo, path);
			mkdirSync(dirname(file), { recursive: true });
			if (content === null) rmSync(file);
			else writeFileSync(file, content);
		}
		git('add', '-A');
		git('commit', '-qm', 'version');
		return git('rev-parse', 'HEAD').toString().trim();
	});
	return { repo, git, commits };
}
