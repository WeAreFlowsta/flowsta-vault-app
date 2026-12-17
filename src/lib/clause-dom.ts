/**
 * The editable area of a clause: lines the person types into, kept to what
 * the agreement format holds. Enter makes a line, Tab moves it in, bold and
 * italic are marks, a reference is a piece that cannot be typed into, and
 * anything pasted is cut down to those. After every change the lines are
 * read back and written as the clause's text.
 */
import { numbersOf, parse, tidy, write, type EditLine, type Run } from "./clause-text";

export interface EditorOptions {
  /** The clause's text to open with. */
  text: string;
  /** The clause's own number, shown before each paragraph's. */
  number: number;
  /** The number of the clause each name refers to. */
  refs: Record<string, number>;
  onText: (text: string) => void;
}

export interface Editor {
  /** Shows other text, when it is not what the editor last wrote. */
  setText: (text: string) => void;
  setNumbers: (number: number, refs: Record<string, number>) => void;
  bold: () => void;
  italic: () => void;
  /**
   * Makes the line an item, or an item a paragraph again. False when
   * nothing could change: the first line has no line above it to be an
   * item under.
   */
  item: () => boolean;
  /** A new line in the same numbered paragraph, where the caret is: what Shift+Enter does. */
  newLine: () => void;
  /** Moves the lines of the selection in (1) or out (-1). */
  indent: (by: 1 | -1) => void;
  /** Puts a reference where the caret was. */
  refer: (ref: string) => void;
  /** The words selected, on one line; empty when there are none. */
  selected: () => string;
  /** Which line the selection is on, counting the lines that hold words; -1 when on none. */
  selectedLine: () => number;
  destroy: () => void;
}

const LINE = "v-ce-line";

const levelOf = (line: Element): 1 | 2 | 3 => {
  const level = Number((line as HTMLElement).dataset.level);
  return level === 2 || level === 3 ? level : 1;
};

/** How a reference reads: the number of what it points at. */
function refLabel(ref: string, refs: Record<string, number>): string | null {
  const name = /^[a-z0-9_]+/.exec(ref)?.[0] ?? "";
  const number = Object.hasOwn(refs, name) ? refs[name] : undefined;
  return number === undefined ? null : `clause ${number}${ref.slice(name.length)}`;
}

function refNode(ref: string, refs: Record<string, number>): HTMLElement {
  const node = document.createElement("span");
  node.className = "v-ce-ref";
  node.dataset.ref = ref;
  node.contentEditable = "false";
  const label = refLabel(ref, refs);
  node.textContent = label ?? `[[${ref}]]`;
  if (!label) node.dataset.gone = "";
  return node;
}

function runNodes(runs: Run[], refs: Record<string, number>): Node[] {
  const nodes: Node[] = [];
  for (const run of tidy(runs)) {
    if (run.ref) {
      nodes.push(refNode(run.ref, refs));
      continue;
    }
    const inner = document.createDocumentFragment();
    run.text.split("\n").forEach((part, n) => {
      if (n > 0) inner.append(document.createElement("br"));
      if (part) inner.append(part);
    });
    let node: Node = inner;
    if (run.italic) {
      const i = document.createElement("i");
      i.append(node);
      node = i;
    }
    if (run.bold) {
      const b = document.createElement("b");
      b.append(node);
      node = b;
    }
    nodes.push(node);
  }
  return nodes;
}

function lineNode(line: EditLine, refs: Record<string, number>): HTMLElement {
  const node = document.createElement("div");
  node.className = LINE;
  node.dataset.level = String(line.level);
  node.append(...runNodes(line.runs, refs));
  if (!node.firstChild) node.append(document.createElement("br"));
  return node;
}

/** Whether an element's own look says bold or italic, or says nothing. */
function lookOf(el: HTMLElement, bold: boolean, italic: boolean): [boolean, boolean] {
  const tag = el.tagName;
  if (tag === "B" || tag === "STRONG") bold = true;
  if (tag === "I" || tag === "EM") italic = true;
  const weight = el.style?.fontWeight;
  if (weight) bold = weight === "bold" || weight === "bolder" || Number(weight) >= 600;
  const style = el.style?.fontStyle;
  if (style) italic = style === "italic" || style === "oblique";
  return [bold, italic];
}

/** A reference as the format writes one, without its brackets. */
const REF = /^[a-z0-9_]{1,40}(?:[.(][a-z0-9.()]{0,39})?$/;

/** The reference an element stands for: only the editor's own pieces are one. */
const refOf = (el: HTMLElement): string | null => {
  const ref = el.dataset?.ref;
  return ref && el.classList.contains("v-ce-ref") && REF.test(ref) ? ref : null;
};

/** What the editor's own writing and the browser's own editing leave in a line. */
const PLAIN = new Set(["DIV", "P", "B", "I", "STRONG", "EM", "BR", "SPAN", "FONT"]);

function readRuns(node: Node, bold: boolean, italic: boolean, out: Run[]): void {
  for (const child of Array.from(node.childNodes)) {
    if (child.nodeType === 3) {
      const text = (child.textContent ?? "").replace(/​/g, "");
      if (text) out.push({ text, bold, italic });
    } else if (child.nodeType === 1) {
      const el = child as HTMLElement;
      const ref = refOf(el);
      if (ref) out.push({ text: "", bold: false, italic: false, ref });
      else if (el.tagName === "BR") out.push({ text: "\n", bold: false, italic: false });
      else {
        if (el.tagName === "DIV" || el.tagName === "P") out.push({ text: "\n", bold: false, italic: false });
        const [b, i] = lookOf(el, bold, italic);
        readRuns(el, b, i, out);
      }
    }
  }
}

/** The lines as they stand on the screen. */
export function read(root: HTMLElement): EditLine[] {
  return Array.from(root.children)
    .filter((child) => child.classList.contains(LINE))
    .map((line) => {
      const runs: Run[] = [];
      readRuns(line, false, false, runs);
      return { level: levelOf(line), runs: tidy(runs) };
    });
}

/**
 * What was copied from another program, as lines: paragraphs, list items
 * by how deep they sit, bold and italic. Everything else is dropped: sizes,
 * colors, fonts, pictures, links. A Word footnote comes in as an item
 * under the line it was marked on.
 */
export function fromHtml(html: string): EditLine[] {
  const body = new DOMParser().parseFromString(html, "text/html").body;
  // Word puts each footnote's text in an element of its own at the end.
  const notes = new Map<string, string>();
  for (const note of Array.from(body.querySelectorAll('[id^="ftn"], [id^="edn"]'))) {
    if (!/^(ftn|edn)\d+$/.test(note.id)) continue;
    const said = (note.textContent ?? "").replace(/^\s*\[?\d+\]?\s*/, "").replace(/\s+/g, " ").trim();
    if (said) notes.set(note.id, said);
    note.remove();
  }
  const lines: (EditLine & { notes: string[] })[] = [];
  let current: (EditLine & { notes: string[] }) | null = null;
  const open = (level: 1 | 2 | 3) => {
    if (current && current.runs.length === 0) current.level = level;
    else {
      current = { level, runs: [], notes: [] };
      lines.push(current);
    }
  };
  const BLOCKS = new Set(["P", "DIV", "H1", "H2", "H3", "H4", "H5", "H6", "LI", "TR", "BLOCKQUOTE", "PRE", "SECTION", "ARTICLE", "DT", "DD"]);
  const SKIP = new Set(["STYLE", "SCRIPT", "HEAD", "META", "TITLE", "LINK", "IMG", "SVG", "OBJECT", "IFRAME", "BUTTON", "INPUT", "SELECT", "TEXTAREA"]);
  const walk = (node: Node, bold: boolean, italic: boolean, depth: number) => {
    for (const child of Array.from(node.childNodes)) {
      if (child.nodeType === 3) {
        const text = (child.textContent ?? "").replace(/[\s ]+/g, " ");
        if (!text.trim() && (!current || current.runs.length === 0)) continue;
        if (!current) open(1);
        current!.runs.push({ text, bold, italic });
        continue;
      }
      if (child.nodeType !== 1) continue;
      const el = child as HTMLElement;
      const tag = el.tagName;
      if (SKIP.has(tag)) continue;
      const css = el.getAttribute("style") ?? "";
      // The number or bullet Word writes before a list paragraph.
      if (/mso-list:\s*Ignore/i.test(css)) continue;
      if (tag === "BR") {
        if (current && current.runs.length) current.runs.push({ text: "\n", bold: false, italic: false });
        continue;
      }
      if (tag === "A") {
        const to = /#_?((?:ftn|edn)\d+)$/.exec(el.getAttribute("href") ?? "")?.[1];
        const said = to ? notes.get(to) : undefined;
        if (said !== undefined) {
          if (!current) open(1);
          current!.notes.push(said);
          continue;
        }
      }
      const [b, i] = /^H[1-6]$/.test(tag) ? [false, false] : lookOf(el, bold, italic);
      if (tag === "UL" || tag === "OL") {
        walk(el, b, i, depth + 1);
        continue;
      }
      if (tag === "TD" || tag === "TH") {
        if (current && current.runs.length) current.runs.push({ text: ", ", bold: false, italic: false });
        walk(el, b, i, depth);
        continue;
      }
      if (BLOCKS.has(tag)) {
        const word = /mso-list:[^;"]*level(\d)/i.exec(css)?.[1];
        const level = tag === "LI" ? (depth >= 2 ? 3 : 2) : word ? (Math.min(3, Number(word) + 1) as 1 | 2 | 3) : 1;
        // A box that only holds other boxes is not a line of its own.
        const holds = Array.from(el.children).some((inner) => BLOCKS.has(inner.tagName) || inner.tagName === "UL" || inner.tagName === "OL" || inner.tagName === "TABLE");
        if (!holds || tag === "LI") open(level);
        walk(el, b, i, depth);
        if (!holds || tag === "LI") current = null;
        continue;
      }
      walk(el, b, i, depth);
    }
  };
  walk(body, false, false, 0);
  const out: EditLine[] = [];
  for (const line of lines) {
    const runs = tidy(line.runs);
    if (runs.length) {
      runs[0].text = runs[0].text.trimStart();
      runs[runs.length - 1].text = runs[runs.length - 1].text.trimEnd();
    }
    if (!tidy(runs).length) continue;
    out.push({ level: line.level, runs: tidy(runs) });
    for (const note of line.notes) out.push({ level: Math.min(3, line.level + 1) as 1 | 2 | 3, runs: [{ text: note, bold: false, italic: false }] });
  }
  return out;
}

/** Plain text that was copied: each line a paragraph, "- " lines items. */
export function fromPlain(text: string): EditLine[] {
  return parse(text.replace(/\r/g, "").replace(/\n(?![ \t]*- |\n)/g, "\n\n"));
}

export function mount(root: HTMLElement, options: EditorOptions): Editor {
  let { number, refs } = options;
  let last = "";
  // Where the caret was when the editor was left, for a toolbar pick.
  let kept: Range | null = null;

  const lines = () => Array.from(root.children).filter((child) => child.classList.contains(LINE)) as HTMLElement[];

  // A line with nothing on it is not kept, so it takes no number and the
  // lines after it do not count it: the numbers shown are the numbers stored.
  const renumber = () => {
    const all = lines();
    const kept = all.filter((line) => !empty(line));
    const numbers = numbersOf(kept.map(levelOf));
    let any = false;
    for (const line of all) line.dataset.n = "";
    kept.forEach((line, n) => {
      const shown = numbers[n].shown;
      line.dataset.n = shown.startsWith(".") ? `${number}${shown}` : shown;
      if (shown) any = true;
    });
    root.toggleAttribute("data-plain", !any);
  };

  /** Everything in the area is a line: what the browser left loose is put in one. */
  const mend = () => {
    let loose: HTMLElement | null = null;
    for (const child of Array.from(root.childNodes)) {
      if (child.nodeType === 1 && (child as HTMLElement).classList.contains(LINE)) {
        loose = null;
        continue;
      }
      if (!loose) {
        loose = lineNode({ level: 1, runs: [] }, refs);
        loose.replaceChildren();
        root.insertBefore(loose, child);
      }
      loose.append(child);
    }
    const all = lines();
    if (all.length === 0) {
      const first = lineNode({ level: 1, runs: [] }, refs);
      root.append(first);
      if (document.activeElement === root) caretIn(first, true);
    }
    // No line sits more than one step under the line with words above it.
    let above = 0;
    for (const line of lines()) {
      // A line typed as "- words" is an item, as it would be read back.
      const first = line.firstChild;
      if (first && first.nodeType === 3 && /^-[ \u00a0]/.test(first.textContent ?? "")) {
        const here = getSelection();
        const inIt = here && here.rangeCount > 0 && here.getRangeAt(0).startContainer === first;
        (first as Text).deleteData(0, 2);
        if (!first.textContent) first.remove();
        line.dataset.level = String(Math.min(3, levelOf(line) + 1));
        if (!line.firstChild) {
          line.append(document.createElement("br"));
          if (inIt) caretIn(line, true);
        }
      }
      const level = Math.min(levelOf(line), above + 1);
      line.dataset.level = String(level);
      if (!line.firstChild) line.append(document.createElement("br"));
      if (!empty(line)) above = level;
    }
  };

  /**
   * Nothing but words, bold, italic and the editor's own references stays
   * in the area. Whatever else arrives, by a way in that was not closed,
   * is cut down to its words; what the browser's own editing leaves keeps
   * no setting that could fetch anything.
   */
  const clean = () => {
    let foreign = false;
    for (const el of Array.from(root.querySelectorAll<HTMLElement>("*"))) {
      if (el.parentNode === root && el.classList.contains(LINE)) continue;
      if (refOf(el)) continue;
      if (!PLAIN.has(el.tagName) || el.hasAttribute("data-ref")) {
        foreign = true;
        break;
      }
      for (const name of el.getAttributeNames()) {
        if (name !== "style" || /url|image|@|\\|expression/i.test(el.getAttribute("style") ?? "")) el.removeAttribute(name);
      }
    }
    if (!foreign) return;
    const text = write(read(root));
    const focused = document.activeElement === root;
    show(text);
    last = "\u0000";
    if (focused) {
      const all = lines();
      caretIn(all[all.length - 1], false);
    }
  };

  const sync = () => {
    clean();
    mend();
    renumber();
    const text = write(read(root));
    if (text !== last) {
      last = text;
      options.onText(text);
    }
  };

  const show = (text: string) => {
    last = text;
    const parsed = parse(text);
    root.replaceChildren(...(parsed.length ? parsed : [{ level: 1 as const, runs: [] }]).map((line) => lineNode(line, refs)));
    renumber();
  };

  const caretIn = (node: Node, atStart: boolean) => {
    const range = document.createRange();
    range.selectNodeContents(node);
    range.collapse(atStart);
    const selection = getSelection();
    selection?.removeAllRanges();
    selection?.addRange(range);
  };

  const range = (): Range | null => {
    const selection = getSelection();
    if (!selection || selection.rangeCount === 0) return null;
    const found = selection.getRangeAt(0);
    if (!root.contains(found.commonAncestorContainer)) return null;
    // A reference is one piece: a place inside it is the place beside it.
    const pieceAt = (node: Node): HTMLElement | null => {
      const el = node.nodeType === 1 ? (node as HTMLElement) : node.parentElement;
      const piece = el?.closest<HTMLElement>("[data-ref]") ?? null;
      return piece && root.contains(piece) ? piece : null;
    };
    const flat = found.collapsed;
    const startIn = pieceAt(found.startContainer);
    const endIn = pieceAt(found.endContainer);
    if (flat && startIn) {
      found.setStartAfter(startIn);
      found.collapse(true);
    } else {
      if (startIn) found.setStartBefore(startIn);
      if (endIn) found.setEndAfter(endIn);
    }
    return found;
  };

  const lineOf = (node: Node | null, offset = 0): HTMLElement | null => {
    if (node === root) return (lines()[Math.min(offset, lines().length - 1)] as HTMLElement) ?? null;
    let at: Node | null = node;
    while (at && at.parentNode !== root) at = at.parentNode;
    return at && at.nodeType === 1 && (at as HTMLElement).classList.contains(LINE) ? (at as HTMLElement) : null;
  };

  const picked = (): HTMLElement[] => {
    const found = range();
    if (!found) return [];
    const first = lineOf(found.startContainer, found.startOffset);
    const end = lineOf(found.endContainer, found.endOffset) ?? first;
    if (!first || !end) return [];
    const all = lines();
    return all.slice(all.indexOf(first), all.indexOf(end) + 1);
  };

  const empty = (line: HTMLElement) => !(line.textContent ?? "").trim() && !line.querySelector("[data-ref]");

  const atStart = (line: HTMLElement, found: Range) => {
    if (!found.collapsed) return false;
    const lead = document.createRange();
    lead.selectNodeContents(line);
    lead.setEnd(found.startContainer, found.startOffset);
    return lead.toString() === "" && !lead.cloneContents().querySelector("[data-ref]");
  };

  /** Splits the line at the caret; what follows the caret is the new line. */
  const split = (): HTMLElement | null => {
    const found = range();
    if (!found) return null;
    found.deleteContents();
    const line = lineOf(found.startContainer, found.startOffset);
    if (!line) return null;
    const tail = document.createRange();
    tail.selectNodeContents(line);
    tail.setStart(found.startContainer, found.startOffset);
    const next = document.createElement("div");
    next.className = LINE;
    next.dataset.level = line.dataset.level ?? "1";
    next.append(tail.extractContents());
    if (!(next.textContent ?? "") && !next.querySelector("[data-ref], br")) next.replaceChildren(document.createElement("br"));
    if (!line.firstChild || (!(line.textContent ?? "") && !line.querySelector("[data-ref], br"))) line.replaceChildren(document.createElement("br"));
    line.after(next);
    return next;
  };

  const shift = (by: 1 | -1) => {
    const all = lines();
    for (const line of picked()) {
      const above = all.indexOf(line) > 0 ? levelOf(all[all.indexOf(line) - 1]) : 0;
      const level = Math.max(1, Math.min(3, above + 1, levelOf(line) + by));
      line.dataset.level = String(level);
    }
    sync();
  };

  const insert = (pasted: EditLine[]) => {
    if (pasted.length === 0) return;
    let found = range();
    if (!found) return;
    found.deleteContents();
    // With every line selected nothing is left to write in: a line is put back.
    if (lines().length === 0 || found.startContainer === root) {
      mend();
      const all = lines();
      const at = all[Math.min(found.startOffset, all.length - 1)];
      const here = document.createRange();
      here.selectNodeContents(at);
      here.collapse(true);
      getSelection()?.removeAllRanges();
      getSelection()?.addRange(here);
      found = here;
    }
    if (pasted.length === 1) {
      const nodes = runNodes(pasted[0].runs, refs);
      const end = nodes[nodes.length - 1];
      const piece = document.createDocumentFragment();
      piece.append(...nodes);
      found.insertNode(piece);
      if (end) {
        const after = document.createRange();
        after.setStartAfter(end);
        after.collapse(true);
        getSelection()?.removeAllRanges();
        getSelection()?.addRange(after);
      }
      return;
    }
    const line = lineOf(found.startContainer, found.startOffset);
    const rest = split();
    if (!line || !rest) return;
    const [first, ...more] = pasted;
    if (empty(line)) {
      line.replaceChildren(...runNodes(first.runs, refs));
      line.dataset.level = String(first.level);
    } else line.append(...runNodes(first.runs, refs));
    let at: HTMLElement = line;
    for (const each of more) {
      const node = lineNode(each, refs);
      at.after(node);
      at = node;
    }
    if (empty(rest)) rest.remove();
    caretIn(at, false);
  };

  const onKey = (event: KeyboardEvent) => {
    const found = range();
    const line = found ? lineOf(found.startContainer, found.startOffset) : null;
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      if (line && found?.collapsed && empty(line) && levelOf(line) > 1) {
        // Enter on an empty item ends the list one step.
        line.dataset.level = String(levelOf(line) - 1);
      } else {
        const next = split();
        if (next) caretIn(next, true);
      }
      sync();
    } else if (event.key === "Tab") {
      event.preventDefault();
      shift(event.shiftKey ? -1 : 1);
    } else if (event.key === "Backspace" && line && found && levelOf(line) > 1 && atStart(line, found)) {
      event.preventDefault();
      line.dataset.level = String(levelOf(line) - 1);
      sync();
    } else if ((event.ctrlKey || event.metaKey) && !event.altKey && (event.key === "b" || event.key === "i")) {
      event.preventDefault();
      document.execCommand(event.key === "b" ? "bold" : "italic");
      sync();
    }
  };

  const take = (from: DataTransfer | null) => {
    const html = from?.getData("text/html") ?? "";
    const plain = from?.getData("text/plain") ?? "";
    const fromRich = html ? fromHtml(html) : [];
    insert(fromRich.length ? fromRich : fromPlain(plain));
    sync();
  };

  const onPaste = (event: ClipboardEvent) => {
    event.preventDefault();
    take(event.clipboardData);
  };

  // A way of putting something in that is not the paste above (a menu, a
  // middle click, a drag) goes through the same cutting down, or not at all.
  const onBefore = (event: InputEvent) => {
    if (event.inputType === "insertFromPaste" || event.inputType === "insertFromYank" || event.inputType === "insertFromPasteAsQuotation") {
      event.preventDefault();
      take(event.dataTransfer);
    } else if (event.inputType === "insertFromDrop" || event.inputType === "insertLink" || event.inputType.startsWith("format") && !/^format(Bold|Italic)$/.test(event.inputType)) {
      event.preventDefault();
    }
  };

  const onBlur = () => {
    kept = range()?.cloneRange() ?? kept;
    setTimeout(() => {
      const now = document.activeElement as HTMLElement | null;
      // Left for the toolbar, the caret's place is still wanted.
      if (now === root || now?.closest?.("[data-ce-tools]")) return;
      // What is shown is what was stored: a mark the format cannot hold is gone.
      kept = null;
      show(last);
    }, 0);
  };

  const onDrop = (event: Event) => event.preventDefault();

  root.addEventListener("keydown", onKey);
  root.addEventListener("input", sync);
  root.addEventListener("paste", onPaste);
  root.addEventListener("beforeinput", onBefore);
  root.addEventListener("blur", onBlur);
  root.addEventListener("drop", onDrop);
  show(options.text);

  const back = () => {
    root.focus();
    if (kept && kept.commonAncestorContainer !== root && root.contains(kept.commonAncestorContainer)) {
      getSelection()?.removeAllRanges();
      getSelection()?.addRange(kept);
      return;
    }
    // With no place of its own, at the end of the words.
    const found = range();
    if (!found || !lineOf(found.startContainer, found.startOffset) || found.startContainer === root) {
      const all = lines();
      const end = all[all.length - 1];
      if (end) {
        if (end.lastChild?.nodeName === "BR" && end.childNodes.length === 1) caretIn(end, true);
        else caretIn(end, false);
      }
    }
  };

  return {
    setText: (text) => {
      if (text !== last) show(text);
    },
    setNumbers: (n, r) => {
      number = n;
      refs = r;
      for (const node of Array.from(root.querySelectorAll<HTMLElement>("[data-ref]"))) {
        const label = refLabel(node.dataset.ref ?? "", refs);
        node.textContent = label ?? `[[${node.dataset.ref}]]`;
        node.toggleAttribute("data-gone", !label);
      }
      renumber();
    },
    bold: () => {
      back();
      document.execCommand("bold");
      sync();
    },
    italic: () => {
      back();
      document.execCommand("italic");
      sync();
    },
    item: () => {
      back();
      const all = picked();
      const before = all.map(levelOf).join();
      const to = all.some((line) => levelOf(line) === 1) ? 1 : -1;
      if (to === 1) shift(1);
      else {
        for (const line of all) line.dataset.level = "1";
        sync();
      }
      return all.map(levelOf).join() !== before;
    },
    newLine: () => {
      back();
      document.execCommand("insertLineBreak");
      sync();
    },
    indent: (by) => {
      back();
      shift(by);
    },
    refer: (ref) => {
      back();
      const found = range();
      if (!found) return;
      found.collapse(false);
      const node = refNode(ref, refs);
      // A space before it, as it will be stored, unless one is there.
      const line = lineOf(found.startContainer, found.startOffset);
      const lead = document.createRange();
      if (line) {
        lead.selectNodeContents(line);
        lead.setEnd(found.startContainer, found.startOffset);
      }
      const said = lead.toString();
      found.insertNode(node);
      if (said && !/[\s("']$/.test(said)) node.before(" ");
      const after = document.createRange();
      after.setStartAfter(node);
      after.collapse(true);
      getSelection()?.removeAllRanges();
      getSelection()?.addRange(after);
      kept = after.cloneRange();
      sync();
    },
    selected: () => {
      const found = range() ?? kept;
      if (!found || found.collapsed || !root.contains(found.commonAncestorContainer)) return "";
      if (lineOf(found.startContainer, found.startOffset) !== lineOf(found.endContainer, found.endOffset)) return "";
      return found.toString().replace(/\s+/g, " ").trim();
    },
    selectedLine: () => {
      const found = range() ?? kept;
      if (!found || !root.contains(found.commonAncestorContainer)) return -1;
      const line = lineOf(found.startContainer, found.startOffset);
      return line ? lines().filter((each) => !empty(each)).indexOf(line) : -1;
    },
    destroy: () => {
      root.removeEventListener("keydown", onKey);
      root.removeEventListener("input", sync);
      root.removeEventListener("paste", onPaste);
      root.removeEventListener("beforeinput", onBefore);
      root.removeEventListener("blur", onBlur);
      root.removeEventListener("drop", onDrop);
    },
  };
}
