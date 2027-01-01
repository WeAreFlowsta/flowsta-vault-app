// Every page in the smallest window the Vault allows (400 by 600): nothing
// reaches past the edge, no part of a page is out of sight sideways, the
// last line of a page clears the bottom bar, and the More sheet covers what
// is behind it. The window is put back at the end.
import { byId, chooseIdentity, click, copyProblems, createIdentityInWizard, fill, PASSWORD, PORT_A, shot, vault } from "../_helpers";

const BAR = ["home", "agreements", "creations", "teams"];
const SHEET: [string, string][] = [["connections", "/identities/"], ["your-data", "/your-data/"], ["activity", "/activity/"], ["settings", "/settings/"]];
let before_ = { width: 1100, height: 750 };
const problems: string[] = [];

/** What does not fit on the page that is open, in words. */
const doesNotFit = () => browser.execute(() => {
  const out: string[] = [];
  const wide = window.innerWidth;
  const said = (e: Element) => `${e.tagName.toLowerCase()} "${((e as HTMLElement).innerText || "").trim().slice(0, 40)}"`;
  const past = document.documentElement.scrollWidth - wide;
  if (past > 0) out.push(`the page is ${past} wider than the window`);
  for (const e of Array.from(document.querySelectorAll<HTMLElement>("main, main *, nav *"))) {
    const box = e.getBoundingClientRect();
    const style = getComputedStyle(e);
    if (!box.width || !box.height || style.visibility === "hidden" || e.closest("svg") || e.closest('[aria-hidden="true"]')) continue;
    // A row that scrolls sideways hides what is at its end.
    if (["auto", "scroll"].includes(style.overflowX) && e.scrollWidth > e.clientWidth + 1) out.push(`scrolls sideways: ${said(e)}`);
    const holds = (e.matches("button, a, input, select, textarea") || Array.from(e.childNodes).some((n) => n.nodeType === 3 && n.textContent?.trim()));
    if (holds && box.width > 2 && (box.right > wide + 1 || box.left < -1)) out.push(`past the edge: ${said(e)}`);
  }
  return Array.from(new Set(out)).slice(0, 8);
});

/** Scrolled to its end, the page's last button or field is above the bar. */
const clearsTheBar = () => browser.execute(() => {
  const bar = document.querySelector('[data-testid="bottom-bar"]')!.getBoundingClientRect().top;
  const all = Array.from(document.querySelectorAll<HTMLElement>("main button, main a, main input")).filter((e) => e.getBoundingClientRect().height > 0);
  const last = all[all.length - 1];
  if (!last) return null;
  last.scrollIntoView({ block: "end" });
  for (let at: HTMLElement | null = last; at; at = at.parentElement) at.scrollTop = at.scrollHeight;
  window.scrollTo(0, document.documentElement.scrollHeight);
  const end = last.getBoundingClientRect().bottom;
  return end > bar + 1 ? `"${(last.innerText || last.tagName).trim().slice(0, 40)}" ends ${Math.round(end - bar)} under the bottom bar` : null;
});

const look = async (name: string) => {
  await browser.pause(1_500);
  await shot(`narrow-${name}`);
  problems.push(...(await doesNotFit()).map((p) => `${name}: ${p}`), ...(await copyProblems(`narrow ${name}`)));
  const under = await clearsTheBar();
  if (under) problems.push(`${name}: ${under}`);
};
const isLit = (name: string) => browser.waitUntil(async () => (await (await byId(`bar-${name}`)).getAttribute("aria-current")) === "page", { timeout: 10_000, timeoutMsg: `"${name}" is open and the bar does not say so` });
const at = (path: string) => browser.waitUntil(async () => (await browser.execute(() => location.pathname)) === path, { timeout: 30_000, timeoutMsg: `never reached ${path}` });

describe("The smallest window", () => {
  before(async function () {
    this.timeout(900_000);
    await browser.waitUntil(async () => (await (await byId("wizard-welcome")).isExisting()) || (await (await byId("unlock-password")).isExisting()) || (await (await byId("menu-status")).isExisting()), { timeout: 120_000, timeoutMsg: "no welcome, lock or home screen" });
    if (await (await byId("wizard-welcome")).isExisting()) {
      await createIdentityInWizard("UI Narrow", `ui-narrow-${Date.now()}@example.com`);
      await click("wizard-finish");
    } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
      await chooseIdentity();
      await fill('[data-testid="unlock-password"]', PASSWORD);
      await click("unlock-submit");
    }
    await (await byId("side-menu")).waitForExist({ timeout: 180_000 });
    before_ = await browser.getWindowSize();
    await browser.setWindowSize(400, 600);
    await (await byId("bottom-bar")).waitForDisplayed({ timeout: 30_000 });
    console.log(`e2e: the window is ${await browser.execute(() => `${innerWidth} by ${innerHeight}`)}`);
  });
  after(async () => { await browser.setWindowSize(before_.width, before_.height); });

  it("the four pages of the bottom bar fit", async () => {
    for (const name of BAR) {
      await click(`bar-${name}`);
      // Home too, pressed while it is the page the window opened with.
      await isLit(name);
      await look(name);
    }
  });

  it("the More sheet covers the page behind it, and its pages fit", async () => {
    for (const [name, path] of SHEET) {
      await click("bar-more");
      await (await byId("side-menu")).waitForDisplayed({ timeout: 10_000 });
      if (name === "connections") {
        await browser.pause(600);
        await shot("narrow-more");
        const ground = await browser.execute(() => getComputedStyle(document.querySelector('[data-testid="side-menu"]')!).backgroundColor);
        // See-through is "rgba(..., 0)" or "transparent".
        expect(ground).not.toMatch(/transparent|, ?0\)$/);
      }
      await (await $(`[data-testid="side-menu"] a[href="${path}"]`)).click();
      await at(path);
      await look(name);
    }
  });

  it("each part of Settings and Connections fits, and so do the forms", async () => {
    for (const [page, path, tabs] of [["settings", "/settings/", "settings-tabs"], ["connections", "/identities/", "connections-parts"]]) {
      await click("bar-more");
      await (await $(`[data-testid="side-menu"] a[href="${path}"]`)).click();
      await at(path);
      // The address changes before the page is drawn.
      await browser.waitUntil(async () => (await $$(`[data-testid="${tabs}"] button`)).length > 1, { timeout: 30_000, timeoutMsg: `${path} shows no parts` });
      const parts = await $$(`[data-testid="${tabs}"] button`).map((b) => b.getText());
      for (const part of parts) {
        for (const one of await $$(`[data-testid="${tabs}"] button`)) if ((await one.getText()) === part) { await one.click(); break; }
        await look(`${page}-${part.toLowerCase()}`);
      }
    }
  });

  it("the bar says which page is open, also coming from a page behind More", async () => {
    await click("bar-more");
    await (await $('[data-testid="side-menu"] a[href="/settings/"]')).click();
    await at("/settings/");
    for (const name of BAR) {
      await click(`bar-${name}`);
      await isLit(name);
      expect(await browser.execute(() => getComputedStyle(document.querySelector('[data-testid="bar-more"]')!).fontWeight)).toBe("500");
    }
  });

  it("nothing was found that does not fit", () => {
    expect(problems).toEqual([]);
  });
});
