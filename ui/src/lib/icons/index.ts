// The app's icons: Lucide (`@lucide/svelte`) for everything, plus the brand logos it doesn't carry.
import type { Component } from 'svelte';
import type { LucideProps } from '@lucide/svelte';
import Discord from './brands/Discord.svelte';
import LastFm from './brands/LastFm.svelte';
import Spotify from './brands/Spotify.svelte';
import Youtube from './brands/Youtube.svelte';

/** An icon as the app hands one around (a nav entry, a settings tab, a menu row): a Lucide
 *  component, or a brand logo, which takes the same props. Render it with `Icon.svelte`. */
export type AppIcon = Component<LucideProps>;

export { Discord, LastFm, Spotify, Youtube };

// Types only: a brand logo has to fit wherever an AppIcon is expected.
[Discord, LastFm, Spotify, Youtube] satisfies AppIcon[];
