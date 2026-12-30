// Two identities in one Vault. The first (made in 01, on two devices, with
// two signatures) and a second made here. Whatever one holds, the other
// must never show: not its signatures, not its devices, not its name.
import { randomBytes } from "node:crypto";
import { byId, chooseIdentity, chip, click, COLD_START_MS, copyProblems, createIdentityInWizard, fill, PASSWORD, PORT_A, shot, timed, visibleText, waitAwake } from "../_helpers";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const goto = async (href: string) => {
  const link = await $(`a[href="${href}"]`);
  await link.waitForDisplayed({ timeout: 30_000 });
  await link.click();
  await browser.waitUntil(async () => (await browser.execute(() => location.pathname)) === href, { timeout: 30_000 });
};
/** The count stands on the Signatures page; the caller is left on Home, where it used to be read. */
const signatureCount = async () => {
  await goto("/sign-it/");
  const count = await byId("signatures-count");
  await count.waitForDisplayed({ timeout: 60_000 });
  await timed("signature count settled", () =>
    waitAwake(async () => (await count.getAttribute("data-loaded")) === "1", { timeout: COLD_START_MS, interval: 3_000, timeoutMsg: "the signature count never finished loading" }));
  const said = (await count.getText()).trim();
  await goto("/");
  return said;
};
const signatureRows = async () => (await $$('[data-testid="signature-row"]')).length;
/** From the lock screen: choose an identity by its name and unlock it. */
const unlockAs = async (name: string) => {
  await (await byId("unlock-password")).waitForDisplayed({ timeout: 90_000 });
  await chooseIdentity(name);
  // Choosing an identity puts the cursor in the password field.
  await browser.waitUntil(async () => browser.execute(() => document.activeElement?.getAttribute("data-testid") === "unlock-password"), { timeout: 10_000, timeoutMsg: "the password field did not take focus after choosing an identity" });
  await fill('[data-testid="unlock-password"]', PASSWORD);
  await click("unlock-submit");
  await chip(300_000);
};
/** What the second identity must look like, now and half a minute from now. */
const expectEmptySecond = async (where: string) => {
  await goto("/");
  expect(await signatureCount()).toBe("0");
  expect(await (await chip()).getText()).toBe("1 device");
  await shot(`i-${where}-overview`);
  await note(`${where} overview`);
  await goto("/sign-it/");
  await browser.pause(30_000); // late arrivals are the failure this looks for
  expect(await signatureRows()).toBe(0);
  await shot(`i-${where}-sign-it`);
  await goto("/");
  expect(await signatureCount()).toBe("0");
  await (await chip()).click();
  await (await $('[data-testid="device-state"][data-mine]')).waitForDisplayed({ timeout: 120_000, timeoutMsg: "the Devices tab never listed this device" });
  // This device and no other: one more here would be one of the first identity's.
  expect(await $$('[data-testid="device-state"]').length).toBe(1);
  await shot(`i-${where}-devices`);
};

describe("two identities in one Vault", () => {
  it("a second identity is made from the lock screen", async () => {
    await (await byId("unlock-password")).waitForDisplayed({ timeout: 90_000 });
    await shot("i-locked");
    await click("identity-add");
    await (await byId("wizard-welcome")).waitForDisplayed({ timeout: 60_000 });
    await note("add another identity");
    // "Not now" at the email: an identity works without one.
    await createIdentityInWizard("UI Second");
    await click("wizard-finish");
    await chip(120_000);
  });

  it("without an email, Home asks for one before a username and keeps the address it was given", async () => {
    await (await byId("home-ask-email")).waitForDisplayed({ timeout: 120_000, timeoutMsg: "Home never asked for an email" });
    expect(await (await byId("home-ask-username")).isExisting()).toBe(false);
    await shot("i-no-email");
    await note("home without an email");
    const email = `ui-second-${Date.now()}@example.com`;
    await fill('[data-testid="home-email-input"]', email);
    await click("home-email-add");
    const waiting = await byId("home-ask-waiting");
    await waiting.waitForDisplayed({ timeout: 90_000, timeoutMsg: "Home never said a link was sent" });
    expect(await (await waiting.$("input")).getValue()).toBe(email);
    await shot("i-email-sent");
    await note("home, link sent");
    // A wrong address is taken back, and the field is there again.
    await click("home-email-change");
    await (await byId("home-ask-email")).waitForDisplayed({ timeout: 30_000 });
  });

  it("an app that asks for an email says so, and can be signed in to without one", async () => {
    const ask = () => fetch(`http://127.0.0.1:${PORT_A}/authenticate`, {
      method: "POST",
      headers: { "content-type": "application/json", origin: "https://dialog-mail.example", "x-flowsta-test-dialog": "1" },
      body: JSON.stringify({ app_name: "Recipe Box", client_id: "flowsta_app_2f0660aa9c7afdda85e8e8fc88e59cbcce79921cdecf9c81a2cbba8e34420a9b", scopes: ["email", "username"], challenge: Buffer.from(randomBytes(8)).toString("base64") }),
    }).then(async (r) => ({ status: r.status, data: (await r.json().catch(() => null)) as any }));
    const asked = ask();
    const title = await byId("auth-title");
    await browser.waitUntil(async () => (await title.getText().catch(() => "")) === "dialog-mail.example asks for an email", { timeout: 30_000, timeoutMsg: "no window asked for an email" });
    expect(await (await byId("auth-email-send")).isEnabled()).toBe(false);
    await shot("i-app-asks-email");
    await note("an app asks for an email");
    // An address given here: a link is sent, the app is told that is why it
    // got no answer, and Home, open behind the window, waits for the link.
    await fill('[data-testid="auth-email"]', `ui-second-${Date.now()}@example.com`);
    await click("auth-email-send");
    await browser.waitUntil(async () => (await (await byId("auth-title")).getText()) === "Check your email", { timeout: 60_000, timeoutMsg: "the window never said a link was sent" });
    await shot("i-app-link-sent");
    await click("auth-email-send");
    const sent = await asked;
    expect(sent.status).toBe(403);
    expect(sent.data?.error).toBe("email_needed");
    await (await byId("home-ask-waiting")).waitForDisplayed({ timeout: 30_000, timeoutMsg: "Home did not notice the address given in the window" });
    await click("home-email-change");
    await (await byId("home-ask-email")).waitForDisplayed({ timeout: 30_000 });
    const again = ask();
    await browser.waitUntil(async () => (await (await byId("auth-title")).getText().catch(() => "")) === "dialog-mail.example asks for an email", { timeout: 30_000, timeoutMsg: "the second time, no window asked for an email" });
    await click("auth-without");
    await browser.waitUntil(async () => (await (await byId("auth-title")).getText()) === "Sign in to dialog-mail.example?", { timeout: 10_000 });
    await click("auth-allow");
    const answer = await again;
    expect(answer.status).toBe(200);
    expect(answer.data?.email ?? null).toBe(null);
  });

  it("the second identity shows none of the first's signatures or devices", async () => {
    await browser.waitUntil(async () => (await visibleText()).includes("UI Second"), { timeout: 60_000, timeoutMsg: "Home never showed the second identity's name" });
    await expectEmptySecond("second-new");
  });

  it("a wrong password is said, and what is typed after it stays", async () => {
    await click("lock-vault");
    await (await byId("unlock-password")).waitForDisplayed({ timeout: 90_000 });
    await chooseIdentity("UI Second");
    await fill('[data-testid="unlock-password"]', "Not-the-one-9");
    await click("unlock-submit");
    await browser.waitUntil(async () => (await (await byId("unlock-problem")).getText()) === "That is not the password. Try again.", { timeout: 60_000, timeoutMsg: "nothing said the password was wrong" });
    // The field is ready with what was typed selected: the next letters take its place, all of them.
    await browser.waitUntil(async () => browser.execute(() => document.activeElement?.getAttribute("data-testid") === "unlock-password"), { timeout: 10_000, timeoutMsg: "the password field did not take focus after a wrong password" });
    await browser.waitUntil(async () => browser.execute(() => {
      const box = document.activeElement as HTMLInputElement;
      return box.selectionStart === 0 && box.selectionEnd === box.value.length;
    }), { timeout: 5_000, timeoutMsg: "the wrong password was not selected" });
    // The driver's own keys always go at the end of a field, whatever is selected.
    for (const letter of "abc") await browser.execute((l: string) => { document.execCommand("insertText", false, l); }, letter);
    await browser.pause(500);
    expect(await (await byId("unlock-password")).getValue()).toBe("abc");
    expect(await (await byId("unlock-problem")).getText()).toBe("");
    await shot("i-wrong-password");
    await fill('[data-testid="unlock-password"]', PASSWORD);
    await click("unlock-submit");
    await chip(300_000);
  });

  it("switching back, the first identity shows its own two signatures and two devices", async () => {
    await click("lock-vault");
    await unlockAs("UI Journey");
    await goto("/");
    // On Home the name is in the band, which shows once the identity is read.
    await browser.waitUntil(async () => (await visibleText()).includes("UI Journey"), { timeout: 60_000, timeoutMsg: "Home never showed the first identity's name" });
    expect(await (await chip()).getText()).toBe("2 devices");
    await shot("i-first-first-paint");
    expect(await signatureCount()).toBe("2");
    await goto("/sign-it/");
    await waitAwake(async () => (await signatureRows()) === 2, { timeout: COLD_START_MS, interval: 3_000, timeoutMsg: "the first identity's Sign It never listed its two signatures" });
    await shot("i-first-sign-it");
    await note("first identity after switching back");
  });

  it("switching again, the second identity still shows none of them", async () => {
    await click("lock-vault");
    await unlockAs("UI Second");
    await browser.waitUntil(async () => (await visibleText()).includes("UI Second"), { timeout: 60_000, timeoutMsg: "Home never showed the second identity's name" });
    await expectEmptySecond("second-again");
  });

  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
