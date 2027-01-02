// "How it works" of a team as a page of blocks, for the specs that read and
// change it: one change is any number of edits, looked over and signed once.
import { byId, click, pick, fill } from "./_helpers";

/** All the words of an element, on screen or not. Empty where there is none. */
export const text = async (id: string) => {
  const found = await byId(id);
  return (await found.isExisting()) ? String((await found.getProperty("textContent")) ?? "") : "";
};
export const there = async (id: string) => (await byId(id)).isExisting();
export const type = (id: string, value: string) => fill(`[data-testid="${id}"]`, value);

/** Opens a part of the team's page by its name. It may still be on its way back from another one. */
export const part = async (label: string) => {
  await browser.waitUntil(async () => {
    for (const tab of await $$('[data-testid="team-tabs"] button')) {
      if ((await tab.getText()) !== label) continue;
      await tab.click();
      return true;
    }
    return false;
  }, { timeout: 30_000, timeoutMsg: `the team's page has no part named ${label}` });
};

/** Picks a start by its template and waits until its words are shown. */
export const startWith = async (template: string, words: string) => {
  await click("team-new-open", 120_000);
  await (await byId("team-new")).waitForDisplayed({ timeout: 30_000 });
  await click(`team-template-${template}`, 60_000);
  await browser.waitUntil(async () => (await text("team-new-line")).includes(words), { timeout: 15_000, timeoutMsg: `the page did not change to ${template}` });
};

/** The team's page of blocks, to read. */
export const how = async () => {
  await part("How it works");
  await browser.waitUntil(() => there("team-page-read"), { timeout: 120_000, timeoutMsg: "How it works shows no blocks" });
};

const at = (name: string) => `[data-testid="team-page-block"][data-part="${name}"]`;
/** What a block says, whether the page is read or written. Empty where it is not on the page. */
export const blockSays = async (name: string) => {
  const block = await $(at(name));
  return (await block.isExisting()) ? String((await block.getProperty("textContent")) ?? "") : "";
};

/** Waits until the Vault has read the page as it is now, or the page of a change that comes later. */
export const settled = async (page = "team-page-edit") => {
  // The page waits for a pause in typing before it asks.
  await browser.pause(400);
  await browser.waitUntil(async () => (await (await byId(page)).getAttribute("data-settled")) === "yes", { timeout: 60_000, timeoutMsg: "the page was not read again" });
};

/** The page opened to be changed. */
export const change = async () => {
  await how();
  await click("team-page-change");
  await (await byId("team-page-edit")).waitForDisplayed({ timeout: 15_000 });
};

/** Opens a block: one on the page, or a usual answer, which then becomes a block. */
export const openBlock = async (name: string) => {
  if (await (await $(at(name))).isExisting()) await (await $(`${at(name)} [data-testid="team-page-closed"]`)).click();
  else {
    if (!(await there(`team-page-lift-${name}`))) await click("team-page-rest-more");
    await click(`team-page-lift-${name}`);
  }
  await (await $(`${at(name)} [data-testid="team-page-open"]`)).waitForDisplayed({ timeout: 15_000, timeoutMsg: `the block ${name} did not open` });
};
export const done = () => click("team-page-done");

/** What the page says is missing, at the block that is open or in the card. */
export const wrong = async (words: string) => {
  await browser
    .waitUntil(async () => `${await text("team-page-wrong")} ${await text("team-page-missing")}`.includes(words), { timeout: 60_000 })
    .catch(async () => {
      throw new Error(`"${words}" was not said; the page said: ${await text("team-page-missing")} ${await text("team-page-wrong")}`);
    });
  expect(await (await byId("team-page-look")).isEnabled()).toBe(false);
};

/** What the change would say: every line shown before signing, without what is struck out or only said aloud. */
export const wouldSay = () =>
  browser.execute(() => {
    const shown = document.querySelector('[data-testid="team-page-review"]')?.cloneNode(true) as HTMLElement | undefined;
    shown?.querySelectorAll("del, .sr-only").forEach((gone) => gone.remove());
    return shown?.textContent ?? "";
  });

/** Looks the change over, and waits for these words, or says what the page gave instead. */
export const look = async (...words: string[]) => {
  await settled();
  const button = await byId("team-page-look");
  await button.waitForEnabled({ timeout: 15_000 }).catch(async () => {
    throw new Error(`the change can't be looked over: ${await text("team-page-count")} ${await text("team-page-missing")} ${await text("team-page-waits")} ${await text("team-page-moved")}`);
  });
  await button.click();
  await reviewed(...words);
};

/** What is shown before signing, once it is there. */
export const reviewed = async (...words: string[]) => {
  await browser.waitUntil(async () => (await there("team-page-review")) || (await there("team-page-failed")), { timeout: 60_000, timeoutMsg: "the change was not shown before signing" });
  if (await there("team-page-failed")) throw new Error(`the change was refused: ${await text("team-page-failed")}`);
  const says = await wouldSay();
  for (const one of words) if (!says.includes(one)) throw new Error(`"${one}" was not shown before signing; the page showed: ${says}`);
};

/** Signs the change, and waits for the page to be read again. */
export const sign = async () => {
  await click("team-page-sign");
  await browser
    .waitUntil(async () => ((await there("team-page-read")) && !(await there("team-page-review"))) || (await there("team-page-failed")), { timeout: 300_000 })
    .catch(() => {
      throw new Error("the page did not come back after signing");
    });
  if (await there("team-page-failed")) throw new Error(`the change was not signed: ${await text("team-page-failed")}`);
};

/** Waits until a block reads this way. */
export const reads = async (name: string, words: string) => {
  await browser.waitUntil(async () => (await blockSays(name)).includes(words), { timeout: 300_000 }).catch(async () => {
    throw new Error(`the block ${name} does not read "${words}"; it reads: ${await blockSays(name)}`);
  });
};

/** Adds a change that comes later, and opens what it changes. */
export const addLater = async (kind: string) => {
  const tabs = await $$('[data-testid="team-page-tabs"] button');
  await tabs[2].click();
  await click(`team-page-add-later-${kind}`);
  await (await byId("team-page-open")).waitForDisplayed({ timeout: 15_000, timeoutMsg: "the change that comes later did not open" });
};
export const inside = async () => {
  await click("team-block-inside");
  await (await byId("team-page-inside")).waitForDisplayed({ timeout: 15_000, timeoutMsg: "the page from then on did not open" });
  await settled("team-page-inside");
};
/** Back to the page the change is on. */
export const outside = async () => {
  await settled("team-page-inside");
  await click("team-page-inside-done");
  await (await byId("team-page-edit")).waitForDisplayed({ timeout: 15_000, timeoutMsg: "Done did not go back to the page" });
  await settled();
};
export { pick };
