// What differs between the two apps. The other files here are the same in both repositories.
export const UPSTREAM = 'SimoHypers/limusic';
export const RENAME_PATH = undefined;
export const REQUIRED_WORKFLOWS = ['Checks', 'Native app', 'Native app (macOS)'];
/** The files that hold the app's version, the first one read for it. */
export const MANIFESTS = ['Cargo.toml', 'native/Cargo.toml'];
export const UPDATING = `Updating
- Topify 2.0 and 1.0 update to this version by themselves
- Linux: the .deb and .rpm do not update themselves, download the new one here
- macOS needs version 15 or later and Apple Silicon. The app is unsigned: the first launch needs \`xattr -dr com.apple.quarantine /Applications/Topify.app\`
`;
/** What a beta is called in this app's versions: 1.2.0-beta.1. */
export const BETA_KIND = 'beta';
