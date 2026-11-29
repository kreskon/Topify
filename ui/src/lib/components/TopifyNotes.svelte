<script lang="ts">
	// What reviewers decided about my lyrics: rejects, takedowns, and approvals that fixed the lines
	// or came with a word. Never who. Opening the tab reads them; their dots stay for this visit.
	import { untrack } from 'svelte';
	import * as api from '$lib/api';
	import { topify, notesRead } from '$lib/topify.svelte';
	import { ago, coverOf } from '$lib/review';
	import { currentLocale, t, type TranslationKey } from '$lib/i18n.svelte';

	let { group, label }: { group: string; label: string } = $props();

	let notes = $state.raw<api.TopifyNote[]>([]);
	const now = Math.floor(Date.now() / 1000);

	/** Which session the list belongs to: an answer for an earlier one is dropped. */
	let asked = 0;
	async function load(mine: number) {
		let found: api.TopifyNote[];
		try {
			found = await api.topifyNotes();
		} catch {
			// An older service, or unreachable: no section.
			return;
		}
		if (mine !== asked) return;
		notes = found;
		// Newest first, so the first one is as far as there is to read.
		if (found[0]?.unread) {
			api.topifyNotesSeen(found[0].id)
				.then(() => mine === asked && notesRead())
				.catch(() => {});
		}
	}
	// Again for another account: signing out and into another one with the tab open.
	$effect(() => {
		const signedIn = topify.signedIn;
		void topify.handle;
		untrack(() => {
			const mine = ++asked;
			notes = [];
			if (signedIn) load(mine);
		});
	});

	function badge(n: api.TopifyNote): { key: TranslationKey; cls: string } {
		if (n.verdict === 'reject') return { key: 'topify.note_rejected', cls: 'bg-destructive/15 text-destructive' };
		if (n.verdict === 'takedown') return { key: 'topify.note_taken_down', cls: 'bg-destructive/15 text-destructive' };
		return { key: n.fixed ? 'topify.note_fixed' : 'topify.note_approved', cls: 'bg-primary/12 text-primary' };
	}
	const body = (n: api.TopifyNote) =>
		n.reason ? t('topify.note_quote', { reason: n.reason }) : n.verdict === 'approve' ? t('topify.note_fixed_silent') : t('topify.note_no_reason');
</script>

{#if notes.length}
	<section class={group}>
		<h3 class={label}>{t('topify.notes_title')}</h3>
		<p class="-mt-0.5 mb-2.5 px-1 text-[13px] text-muted-foreground">{t('topify.notes_hint')}</p>
		<div data-settings-card class="divide-y divide-border/60 overflow-hidden rounded-xl border bg-card">
			{#each notes as n (n.id)}
				{@const b = badge(n)}
				{@const cover = coverOf(n.video_id)}
				<div class="flex items-start gap-3 px-4 py-3">
					<span class="mt-[18px] size-2 shrink-0 rounded-full {n.unread ? 'bg-primary' : ''}"></span>
					{#if cover}
						<img src={cover} alt="" class="size-10 shrink-0 rounded-md object-cover" draggable="false" loading="lazy" />
					{/if}
					<div class="min-w-0 flex-1">
						<div class="flex flex-wrap items-center gap-x-2 gap-y-1">
							<span class="truncate text-sm font-semibold">{n.title}</span>
							<span class="truncate text-[13px] text-muted-foreground">{n.artist}</span>
							<span class="rounded-full px-2 py-px text-[11px] font-semibold {b.cls}">{t(b.key)}</span>
							<span class="ml-auto text-xs text-muted-foreground">{ago(n.at, now, currentLocale.id)}</span>
						</div>
						<p class="mt-1 text-[13px] leading-relaxed {n.reason ? '' : 'text-muted-foreground'}">{body(n)}</p>
					</div>
				</div>
			{/each}
		</div>
	</section>
{/if}
