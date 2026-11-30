// What a saved theme or font row becomes after the presets and bundled fonts change. Plain
// functions, so `theme-migrate.check.ts` can run them under node without the runes around them.

/** Presets that kept their palette under a new name: the saved id moves over to the new one. */
const RENAMED_THEMES: Record<string, string> = {
	catppuccin: 'lofi',
	tokyonight: 'citypop'
};

/** Bundled fonts that were dropped for having no Cyrillic: in a Russian UI they never showed. */
const DROPPED_FONTS = [
	"'Oxanium Variable', sans-serif",
	"'DM Sans Variable', sans-serif",
	"'Outfit Variable', sans-serif"
];

/** The theme to start in: a renamed one under its new id, anything unknown as the default. */
export function migrateThemeId(stored: string | null, known: readonly string[]): string {
	const id = stored === null ? null : (RENAMED_THEMES[stored] ?? stored);
	return id !== null && known.includes(id) ? id : 'default';
}

/** A font row on a dropped font goes back to following the theme (`null`). */
export function migrateFont(value: string | null): string | null {
	return value !== null && DROPPED_FONTS.includes(value) ? null : value;
}
