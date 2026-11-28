/** One feature or control on the Help page (D764): its name, what it does, how to reach it. */
export type HelpEntry = Readonly<{ name: string; what: string; how: string }>;

/** The entries of one part of the app, under its heading. */
export type HelpGroup = Readonly<{ id: string; title: string; entries: readonly HelpEntry[] }>;

/** An entry, written as one call so the content files read as a list. */
export const entry = (name: string, what: string, how: string): HelpEntry => ({ name, what, how });
