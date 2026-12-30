// Disconnect is inside an app's row on Connections and asks once more, in a
// dialog of the Vault's own that says what happens. Cancel keeps the app;
// Disconnect removes it.
import { byId, chip, click, devOp, fill, PASSWORD, PORT_A, vault } from "../_helpers";

const CLIENT = "disconnect_test_app";
const APP_NAME = "Disconnect test";

describe("Connections: Disconnect asks once more", () => {
  it("shows the ask, Cancel keeps the app, Disconnect removes it", async function () {
    this.timeout(300_000);
    const status = (await vault(PORT_A, "/status")).data || {};
    if (!status.unlocked) {
      await (await byId("unlock-password")).waitForDisplayed({ timeout: 90_000 });
      const row = await $('[data-testid="identity-row"]');
      if (await row.isExisting()) await row.click();
      await fill('[data-testid="unlock-password"]', PASSWORD);
      await click("unlock-submit");
      await chip(300_000);
    }
    const linked = await devOp(PORT_A, { op: "connect", client_id: CLIENT, app_name: APP_NAME, origin: "yoai://disconnect-test" });
    expect(linked.connected).toBe(true);
    try {
      const link = await $('a[href="/identities/"]');
      await link.waitForDisplayed({ timeout: 30_000 });
      await link.click();
      await browser.waitUntil(async () => (await browser.execute(() => location.pathname)) === "/identities/", { timeout: 30_000 });
      const row = async () => $(`[data-testid="linked-app"][data-name="${APP_NAME}"]`);
      await browser.waitUntil(async () => (await $$('[data-testid="connections-parts"] button')).length === 3, { timeout: 60_000, timeoutMsg: "Connections has no three parts" });
      await (await $$('[data-testid="connections-parts"] button'))[1].click();
      await (await row()).waitForDisplayed({ timeout: 60_000, timeoutMsg: "the app is not listed under Apps" });
      // Closed, a row is a name and one line: Disconnect is one step in.
      expect(await (await (await row()).$('[data-testid="disconnect-app"]')).isDisplayed()).toBe(false);
      await (await (await row()).$("button")).click();
      const press = await (await row()).$('[data-testid="disconnect-app"]');
      await press.waitForDisplayed({ timeout: 10_000 });
      await press.click();
      const ask = await byId("disconnect-confirm");
      await ask.waitForDisplayed({ timeout: 10_000 });
      expect(await ask.getText()).toContain(`Disconnect ${APP_NAME}?`);
      expect(await ask.getText()).toContain("What it already has stays with it.");
      await click("disconnect-cancel");
      await browser.waitUntil(async () => !(await (await byId("disconnect-confirm")).isExisting()), { timeout: 10_000 });
      expect(await (await row()).isDisplayed()).toBe(true);
      console.log("e2e: disconnect ask shown; Cancel kept the app");
      await (await (await row()).$('[data-testid="disconnect-app"]')).click();
      await click("disconnect-yes");
      await browser.waitUntil(async () => !(await (await row()).isExisting()), { timeout: 30_000, timeoutMsg: "the app is still listed after Disconnect" });
      expect(await (await byId("connections-said")).getText()).toContain(`${APP_NAME} is disconnected.`);
      console.log("e2e: Disconnect removed the app");
    } finally {
      await devOp(PORT_A, { op: "disconnect", client_id: CLIENT }).catch(() => null);
    }
  });
});
