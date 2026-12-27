/**
 * What a drop-down decides without the page: which choices a search leaves
 * and which way the panel opens. (Moving by keys is in the part itself.)
 */

export interface DropChoice {
  value: string;
  label: string;
  /** A second line, only where the name is not enough. */
  note?: string;
  /** How many things wait there. */
  count?: number;
}

/** More than this many choices get a search field. */
export const SEARCH_ABOVE = 8;
/** This many or fewer are shown as choices, not hidden in a drop-down. */
export const SHOWN_UP_TO = 4;

const plain = (text: string) =>
  text.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase().trim();

/** The choices a search leaves: every word typed is somewhere in the name or its second line. */
export function found(choices: DropChoice[], typed: string): DropChoice[] {
  const words = plain(typed).split(/\s+/).filter(Boolean);
  if (words.length === 0) return choices;
  return choices.filter((choice) => {
    const text = plain(`${choice.label} ${choice.note ?? ""}`);
    return words.every((word) => text.includes(word));
  });
}

/** True when the panel should open upward: no room below, and more above. */
export function opensUp(top: number, bottom: number, windowHeight: number, panel = 360): boolean {
  const below = windowHeight - bottom;
  return below < panel && top > below;
}
