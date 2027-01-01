// A request a program leaves waiting. A program on this computer may ask for
// a file signature with `keep`, close, and read the answer later; the Vault
// holds the request in "Waiting for you" for up to a day, where an ordinary
// request is given up after a minute.
//   1. Asked while the Vault is locked: it is still waiting after the minute
//      an ordinary request gets, shows its dialog after unlock, and the
//      answer is read from the request's id.
//   2. Asked while unlocked and left on screen past the minute: still there,
//      and a "Deny" is what the program reads.
//   3. A web page cannot leave a request waiting: it is told so.
// That only the identity a request was put to can answer it is checked in
// the Rust tests (it needs a second identity unlocked in between).
import { byId, chooseIdentity, click, copyProblems, fill, PASSWORD, PORT_A, randomHash, shot, vault, waitAwake } from "../_helpers";

const PROGRAM = "flowsta-e2e://kept-requests";
/** Longer than the minute an ordinary request waits. */
const PAST_THE_MINUTE_MS = 75_000;

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };

const ask = (origin: string, extra: Record<string, unknown> = {}) =>
  fetch(`http://127.0.0.1:${PORT_A}/sign-document`, {
    method: "POST",
    headers: { "content-type": "application/json", origin, "x-flowsta-test-dialog": "1" },
    body: JSON.stringify({ file_hash: randomHash(), label: "kept-request.txt", app_name: "Kept request test", commit: false, job: true, keep: true, ...extra }),
  }).then(async (r) => ({ status: r.status, data: (await r.json().catch(() => null)) as any }));

const standing = async (id: string) => (await vault(PORT_A, `/op-status/${id}`)).data || {};
const shown = async (id: string) => (await byId(id)).isDisplayed().catch(() => false);

async function unlock() {
  await (await byId("unlock-password")).waitForDisplayed({ timeout: 90_000 });
  await chooseIdentity();
  await fill('[data-testid="unlock-password"]', PASSWORD);
  await click("unlock-submit");
}

describe("a request a program leaves waiting", () => {
  it("asked while locked: it outlasts the minute, shows after unlock, and the answer is read by its id", async function () {
    this.timeout(600_000);
    const status = (await vault(PORT_A, "/status")).data || {};
    if (status.unlocked) {
      await click("lock-vault");
    }
    await (await byId("unlock-password")).waitForDisplayed({ timeout: 90_000 });

    const started = await ask(PROGRAM);
    console.log(`e2e: kept request while locked -> ${started.status} ${JSON.stringify(started.data)}`);
    expect(started.status).toBe(200);
    expect(typeof started.data?.job_id).toBe("string");
    expect(started.data?.kept).toBe(true);
    const id = started.data.job_id as string;
    expect((await standing(id)).stage).toBe("waiting_unlock");

    await browser.pause(PAST_THE_MINUTE_MS);
    expect((await standing(id)).stage).toBe("waiting_unlock");
    console.log("e2e: still waiting for the unlock after the minute");

    await unlock();
    await browser.waitUntil(() => shown("document-sign-dialog"), { timeout: 300_000, timeoutMsg: "the kept request never showed its dialog after unlock" });
    expect((await standing(id)).stage).toBe("awaiting_approval");
    await shot("k-01-kept-after-unlock");
    await note("kept request, after unlock");

    // A program asked, so the yes needs the Vault's password.
    expect(await (await byId("sign-approve")).isEnabled()).toBe(false);
    await fill('[data-testid="prove-password"]', PASSWORD);
    await click("sign-approve");
    await browser.waitUntil(async () => ["done", "failed"].includes((await standing(id)).stage), { timeout: 120_000, timeoutMsg: "the kept request was approved and never settled" });
    const answer = await standing(id);
    console.log(`e2e: kept request answered -> ${answer.stage}`);
    expect(answer.stage).toBe("done");
    expect(typeof (answer.result?.signature ?? answer.signature)).toBe("string");
    expect(await shown("document-sign-dialog")).toBe(false);
  });

  it("left on screen past the minute it is still there, and a Deny is what the program reads", async function () {
    this.timeout(400_000);
    const started = await ask(PROGRAM);
    expect(started.status).toBe(200);
    expect(started.data?.kept).toBe(true);
    const id = started.data.job_id as string;
    await browser.waitUntil(() => shown("document-sign-dialog"), { timeout: 30_000, timeoutMsg: "the kept request showed no dialog" });

    // Moving the mouse now and then, as a person reading would: the Vault
    // must not lock itself under the wait.
    const until = Date.now() + PAST_THE_MINUTE_MS;
    await waitAwake(async () => Date.now() > until, { timeout: PAST_THE_MINUTE_MS + 30_000, interval: 5_000 });
    expect(await shown("document-sign-dialog")).toBe(true);
    expect((await standing(id)).stage).toBe("awaiting_approval");
    console.log("e2e: still on screen after the minute");
    await shot("k-02-kept-past-the-minute");

    await click("document-sign-deny");
    await browser.waitUntil(async () => ["done", "failed"].includes((await standing(id)).stage), { timeout: 60_000, timeoutMsg: "the kept request was denied and never settled" });
    const answer = await standing(id);
    console.log(`e2e: kept request denied -> ${answer.stage} ${answer.error ?? ""}`);
    expect(answer.stage).toBe("failed");
    expect(await shown("document-sign-dialog")).toBe(false);
  });

  it("a web page cannot leave a request waiting", async function () {
    this.timeout(120_000);
    const page = ask("https://kept-request.example");
    await browser.waitUntil(() => shown("document-sign-dialog"), { timeout: 30_000, timeoutMsg: "the web page's request showed no dialog" });
    await click("document-sign-deny");
    const started = await page;
    console.log(`e2e: a web page asking to be kept -> ${started.status} kept=${started.data?.kept}`);
    expect(started.data?.kept).not.toBe(true);
  });

  it("no screen showed wording the app must never show", () => {
    expect(problems).toEqual([]);
  });
});
