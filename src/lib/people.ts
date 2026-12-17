/**
 * Naming a person by username or identity, wherever one is asked for: what
 * was typed is looked up while it is typed, and the line under the field
 * says who it names.
 */
import type { Person } from "./agreements";
import { identityOf } from "./builder";

/** What has been looked up so far, by the username or identity it was looked up by. */
export type Looked = Record<string, "looking" | "nobody" | "failed" | Person>;

/** How a person who was looked up is named on these steps. */
export const nameOfFound = (found: Person): string =>
  found.username
    ? found.display_name
      ? `${found.display_name} (@${found.username})`
      : `@${found.username}`
    : (found.display_name ?? "");

/** True for an identity, whole or still being typed or pasted: never a username. */
export const looksLikeIdentity = (typed: string): boolean =>
  /^(did:|uhCAk)/.test(typed.trim());

/** What was typed, as a username to look up: nothing for an identity or for too little. */
export const usernameOf = (typed: string): string | null => {
  if (looksLikeIdentity(typed)) return null;
  const name = typed.trim().replace(/^@/, "").toLowerCase();
  return /^[a-z][a-z0-9_-]{1,}$/.test(name) ? name : null;
};

/** What is said under a typed username about who it names. */
export const foundLine = (
  typed: string,
  looked: Looked,
  mine = "That is you. You are in the agreement already.",
): string => {
  const value = typed.trim();
  if (!value || identityOf(value)) return "";
  if (looksLikeIdentity(value))
    return "An identity starts with uhCAk and is 53 characters long. This one is not whole yet.";
  const name = usernameOf(value);
  // One letter so far: still being typed.
  if (/^@?[a-zA-Z]?$/.test(value)) return "";
  if (!name)
    return "A username starts with a letter and has letters, numbers, - or _.";
  const found = looked[name];
  if (!found || found === "looking") return `Looking for @${name}...`;
  if (found === "failed")
    return "That could not be looked up just now. It is looked up again when you press Next.";
  if (found === "nobody")
    return `Nobody has the username @${name}. Check the spelling, or leave this empty and name them later.`;
  if (found.is_me) return mine;
  const who = found.display_name
    ? `${found.display_name} (@${name})`
    : `@${name}`;
  return (
    `Found: ${who}.` +
    (found.known ? " You have an agreement with them already." : "") +
    (found.has_vault
      ? ""
      : " They have no Flowsta Vault yet, so they get a link to it.")
  );
};


/**
 * The same line where one person is asked for by itself (a team's member,
 * a computer that keeps a team's work): who a username or an identity
 * names. `email` is true where an email address may be typed in its place.
 */
export const personLine = (
  typed: string,
  looked: Looked,
  mine: string,
  email = false,
): string => {
  const value = typed.trim();
  if (!value) return "";
  if (email && value.includes("@") && !value.startsWith("@")) return "";
  const did = identityOf(value);
  if (did) {
    const found = looked[did];
    if (!found || found === "looking") return "Looking them up...";
    if (found === "failed" || found === "nobody")
      return "No name is known for this identity. It can still be added.";
    if (found.is_me) return mine;
    return nameOfFound(found)
      ? `Found: ${nameOfFound(found)}.`
      : "No name is known for this identity. It can still be added.";
  }
  if (looksLikeIdentity(value))
    return "An identity starts with uhCAk and is 53 characters long. This one is not whole yet.";
  if (/^@?[a-zA-Z]?$/.test(value)) return "";
  const name = usernameOf(value);
  if (!name)
    return "A username starts with a letter and has letters, numbers, - or _.";
  const found = looked[name];
  if (!found || found === "looking") return `Looking for @${name}...`;
  if (found === "failed") return "That could not be looked up just now.";
  if (found === "nobody")
    return `Nobody has the username @${name}. Check the spelling.`;
  if (found.is_me) return mine;
  return `Found: ${found.display_name ? `${found.display_name} (@${name})` : `@${name}`}.`;
};

/** What to look up for what was typed: the whole identity, the username, or nothing. */
export const lookupKey = (typed: string): string | null =>
  identityOf(typed) ?? usernameOf(typed);
