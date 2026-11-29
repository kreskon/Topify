// The app's icons: Lucide (`@lucide/svelte`) for everything, plus the brand logos it doesn't carry
// and the few icons of the app's own (`local/`).
import type { Component } from 'svelte';
import type { LucideProps } from '@lucide/svelte';
import Discord from './brands/Discord.svelte';
import LastFm from './brands/LastFm.svelte';
import Spotify from './brands/Spotify.svelte';
import Youtube from './brands/Youtube.svelte';
import DynamicShuffle from './local/DynamicShuffle.svelte';
import GoBackward15 from './local/GoBackward15.svelte';
import GoForward15 from './local/GoForward15.svelte';
import Suggested from './local/Suggested.svelte';
import UserLove from './local/UserLove.svelte';

/** An icon as the app hands one around (a nav entry, a settings tab, a menu row): a Lucide
 *  component, a brand logo or a local icon, which take the same props. Render it with `Icon.svelte`. */
export type AppIcon = Component<LucideProps>;

export { Discord, LastFm, Spotify, Youtube };
export { DynamicShuffle, GoBackward15, GoForward15, Suggested, UserLove };

// Types only: a brand logo or a local icon has to fit wherever an AppIcon is expected.
[Discord, LastFm, Spotify, Youtube, DynamicShuffle, GoBackward15, GoForward15, Suggested, UserLove] satisfies AppIcon[];
