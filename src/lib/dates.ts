/**
 * How the Vault writes a day: "January 6, 2027", everywhere, as agreements
 * and the website do. One page never shows two ways.
 */
const LONG = { month: "long", day: "numeric", year: "numeric" } as const;
const SHORT = { month: "short", day: "numeric", year: "numeric" } as const;

/** The day a moment falls on where this person is. */
export const localDay = (ms: number): string => new Date(ms).toLocaleDateString("en-US", LONG);

/** A day as an agreement means it, the same for everyone who reads it (UTC). */
export const agreedDay = (ms: number): string => new Date(ms).toLocaleDateString("en-US", { ...LONG, timeZone: "UTC" });

/** "Jan 6, 2027", where there is little room. */
export const shortDay = (ms: number): string => new Date(ms).toLocaleDateString("en-US", SHORT);

/** "January 6": this year's, or where the year stands beside it. */
export const dayOfYear = (ms: number): string => new Date(ms).toLocaleDateString("en-US", { month: "long", day: "numeric" });

/** "Jan 6". */
export const shortDayOfYear = (ms: number): string => new Date(ms).toLocaleDateString("en-US", { month: "short", day: "numeric" });
