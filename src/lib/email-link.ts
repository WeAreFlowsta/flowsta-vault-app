/**
 * The link that confirms an email: sent to an address the person adds, or
 * sent again to the one held. Used by Home and by the window of an app that
 * asks for an email. A string says what went wrong, in the person's words.
 */
import { invoke } from "@tauri-apps/api/core";
import type { EmailGiven } from "~/lib/asks";
import { normalizeEmail } from "~/lib/email";
import { settingsError } from "~/lib/settings";

export async function sendLinkAgain(apiUrl: string, email: string): Promise<EmailGiven | string> {
  try {
    const grant = await invoke<{ token: string }>("vault_grant_login", { apiUrl });
    const resp = await fetch(`${apiUrl}/auth/resend-verification`, {
      method: "POST",
      headers: { "content-type": "application/json", authorization: `Bearer ${grant.token}` },
      body: JSON.stringify({ email }),
    });
    if (resp.ok) return { done: "sent", to: email };
    const why = await resp.json().then((body) => String(body?.error ?? ""), () => "");
    if (/already verified/i.test(why)) return { done: "confirmed", to: email };
    return resp.status === 429 ? "That was sent too often. Wait a while and try again." : "It could not be sent. Try again in a few minutes.";
  } catch {
    return "Flowsta could not be reached. Check your connection and try again.";
  }
}

export async function addEmail(apiUrl: string, typed: string): Promise<EmailGiven | string> {
  const to = normalizeEmail(typed);
  try {
    if ((await invoke<string>("add_account_email", { apiUrl, email: to })) === "confirmed") return { done: "confirmed", to };
    // Flowsta says yes to every address and sends nothing to one that has an
    // identity already: then nothing is waiting to be opened.
    const now = await invoke<{ status: string; email: string | null }>("check_email_change", { apiUrl }).catch(() => null);
    if (now?.status === "current" && now.email !== to) return "No link could be sent to that address. Try another one.";
    return { done: now?.status === "current" ? "confirmed" : "sent", to };
  } catch (e) {
    return String(e).includes("email_mismatch") ? "This identity has another address. Type the one you gave it." : settingsError(e);
  }
}
