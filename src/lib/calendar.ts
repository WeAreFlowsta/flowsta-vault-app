/**
 * Days for a calendar a person picks a date from. Dates are plain days,
 * "2026-12-29", with no time and no time zone.
 */

export interface Day {
  /** "2026-12-29" */
  iso: string;
  day: number;
  /** False for the days of the months before and after that fill the first and last week. */
  inMonth: boolean;
}

const two = (n: number) => String(n).padStart(2, "0");

export function isoOf(year: number, month: number, day: number): string {
  return `${String(year).padStart(4, "0")}-${two(month)}-${two(day)}`;
}

/** The year, month (1 to 12) and day of a plain day, or null when it is not one. */
export function partsOf(iso: string): { year: number; month: number; day: number } | null {
  const found = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (!found) return null;
  const [year, month, day] = [Number(found[1]), Number(found[2]), Number(found[3])];
  const real = new Date(Date.UTC(year, month - 1, day));
  if (real.getUTCFullYear() !== year || real.getUTCMonth() !== month - 1 || real.getUTCDate() !== day) return null;
  return { year, month, day };
}

/** The weeks of a month, Sunday first, each of seven days. */
export function weeksOf(year: number, month: number): Day[][] {
  const first = new Date(Date.UTC(year, month - 1, 1));
  const start = new Date(first);
  start.setUTCDate(1 - first.getUTCDay());
  const weeks: Day[][] = [];
  const at = new Date(start);
  do {
    const week: Day[] = [];
    for (let i = 0; i < 7; i++) {
      week.push({
        iso: isoOf(at.getUTCFullYear(), at.getUTCMonth() + 1, at.getUTCDate()),
        day: at.getUTCDate(),
        inMonth: at.getUTCMonth() === month - 1 && at.getUTCFullYear() === year,
      });
      at.setUTCDate(at.getUTCDate() + 1);
    }
    weeks.push(week);
  } while (at.getUTCMonth() === month - 1 && at.getUTCFullYear() === year);
  return weeks;
}

/** The month before or after: `by` is -1 or 1 (or 12 for a year). */
export function monthMoved(year: number, month: number, by: number): { year: number; month: number } {
  const at = new Date(Date.UTC(year, month - 1 + by, 1));
  return { year: at.getUTCFullYear(), month: at.getUTCMonth() + 1 };
}

export const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/** "December 29, 2026", or "" when it is not a day. */
export function dayInWords(iso: string): string {
  const parts = partsOf(iso);
  return parts ? `${MONTHS[parts.month - 1]} ${parts.day}, ${parts.year}` : "";
}

/** Today as a plain day, by this computer's own calendar. */
export function today(): string {
  const now = new Date();
  return isoOf(now.getFullYear(), now.getMonth() + 1, now.getDate());
}

/** Today as a plain day in UTC, which is how a team counts its days. */
export function utcToday(now = Date.now()): string {
  return new Date(now).toISOString().slice(0, 10);
}

/** Whether a day can be picked: not before `first`, where there is one. */
export function pickable(iso: string, first?: string): boolean {
  return !first || iso >= first;
}
