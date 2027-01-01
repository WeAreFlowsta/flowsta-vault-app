import type { Plugin } from "vite";

/** The text with the one place `what` stands replaced; more or fewer is another Qwik. */
const once = (text: string, what: RegExp, to: string): string => {
  const found = [...text.matchAll(new RegExp(what, "g"))].length;
  if (found !== 1) throw new Error(`${what} stands there ${found} times`);
  return text.replace(what, to);
};

/** What Qwik calls something in its own file: the builds made small give it a short name. */
const nameOf = (code: string, exported: string): string => (code.match(new RegExp(`([\\w$]+) as ${exported}\\b`))?.[1] ?? exported).replace(/\$/g, "\\$");

/**
 * Qwik's own code, with one thing changed: what is read off an ordinary
 * object is not marked as a value that never changes.
 */
export const fresh = (code: string): string => {
  const [prop, signal, never] = ["_wrapProp", "_wrapSignal", "_IMMUTABLE"].map((name) => nameOf(code, name));
  const at = (name: string, from = 0) => from + code.slice(from).search(new RegExp(`(?<![\\w$])${name} ?= ?\\(`));
  const start = at(prop);
  const middle = at(signal, start + 1);
  const end = code.indexOf("}", code.indexOf("{", middle));
  // Said last in the one; asked for in the other.
  const wrapProp = once(code.slice(start, middle), new RegExp(`(return |: ?)${never}(?=;|\\})`), "$1undefined");
  const wrapSignal = once(code.slice(middle, end), new RegExp(`=== ?${never}(?![\\w$])`), "===undefined");
  if (start < 0 || middle <= start || end < middle) throw new Error("the two functions are not there");
  return code.slice(0, start) + wrapProp + wrapSignal + code.slice(end);
};

/**
 * Qwik takes `<Part number={team.number} />` for a value that never changes
 * when `team` is an ordinary object, and keeps the first one for as long as
 * the part is on the page: what is read again later never reaches it. Here
 * such a value is handed on like any other. A Qwik this does not fit stops
 * the build, so that it is looked at and not lost.
 */
export const freshQwikProps = (): Plugin => {
  let [pages, fits] = [false, false];
  return {
    name: "fresh-qwik-props",
    enforce: "pre",
    configResolved(config) {
      pages = config.command === "build" && !config.build.ssr;
    },
    transform(code, id) {
      if (!/@builder\.io\/qwik\/dist\/core(\.\w+)?\.[cm]js(\?|$)/.test(id)) return null;
      try {
        const out = { code: fresh(code), map: null };
        fits = true;
        return out;
      } catch (why) {
        throw new Error(`qwik-props.ts does not fit this version of Qwik (${id}): ${why}`);
      }
    },
    buildEnd(failed) {
      if (!failed && pages && !fits) throw new Error("qwik-props.ts never saw Qwik's own code: its file is another one now");
    },
  };
};
