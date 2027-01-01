/**
 * Setting up: what each press of ~/components/door/Setup does. A new
 * identity (with an email or without one), one the person has already (from
 * another device, or with its 24 words), or an account made on flowsta.com
 * before the Vault, which moves in.
 */
import { $, component$, noSerialize, useSignal, useStore, useVisibleTask$, type NoSerialize, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Setup, type SetupAct } from "~/components/door/Setup";
import { normalizeEmail } from "~/lib/email";
import { REMOVE_FAILED } from "~/lib/settings";
import { emailProblem, firstWrong, movingSays, newSetup, pairProblem, passwordProblem, pickAsked, setupError, tidyWords, wordsProblem, type SetupState } from "~/lib/setup";

declare const __API_URL__: string;

interface SetupWizardProps {
  onComplete$: QRL<() => void>;
  /** "add": another identity beside the ones already here. Cancel returns
   *  to the unlock screen, and an account from flowsta.com cannot move in
   *  (that needs a device with no identity yet). */
  mode?: "add";
  /** Opens further on: the person has the identity already. */
  start?: "start" | "have" | "restore";
  onCancel$?: QRL<() => void>;
}

/** What signing in to an account from before the Vault answers. */
interface SignedIn {
  requires_2fa: boolean;
  temp_token: string | null;
  token: string | null;
}

/** What the account gave, for the moment the move takes. */
interface Account {
  jwt: string;
  password: string;
  /** Between the password and the two-factor code. */
  halfway: string;
  /** The words that opened it, where no password did. */
  phrase: string;
}

const PHRASE_FILE = (words: string) => `Your Flowsta recovery phrase

These 24 words are your identity. Anyone who has them can pretend to be you.
Print this or keep it somewhere safe that is not this device, then delete this file.

${words}
`;

export const SetupWizard = component$<SetupWizardProps>((props) => {
  const s = useStore<SetupState>(newSetup(props.start), { deep: true });
  const account = useStore<Account>({ jwt: "", password: "", halfway: "", phrase: "" });
  const invited = useSignal(false);
  const done = useSignal<"copy" | "save" | null>(null);
  const stopListening = useSignal<NoSerialize<() => void>>();

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    cleanup(() => stopListening.value?.());
    // For the unlock screen alone: here there is nothing left of what it was about.
    sessionStorage.removeItem(REMOVE_FAILED);
    invited.value = await invoke<{ held: number }>("invites_waiting").then((r) => r.held > 0, () => false);
  });

  /** It is here. Who it is, as the Vault has it now. */
  const ready = $(async (did: string) => {
    const me = await invoke<{ did: string; display_name: string | null; web_username: string | null }>("get_identity").catch(() => null);
    s.who = { id: me?.did ?? did, name: me?.display_name || (me?.web_username ? `@${me.web_username}` : "") || s.name.trim() };
    // Nothing of what was typed is kept on a page that stays open.
    [s.words, s.phrase, s.password, s.loginPassword, s.digits, s.typed] = ["", "", "", "", "", ["", "", ""]];
    [account.jwt, account.password, account.halfway, account.phrase] = ["", "", "", ""];
    s.step = "ready";
  });

  /** The 24 words are made once: they may be on paper by the time the person goes back a step. */
  const showWords = $(async (made?: string) => {
    if (made || !s.words) {
      s.words = made ?? (await invoke<string>("generate_new_mnemonic"));
      [s.asked, s.typed, s.checked] = [pickAsked(), ["", "", ""], false];
    }
    s.step = "phrase";
  });

  const create = $(async () => {
    const email = normalizeEmail(s.email) || null;
    const name = s.name.trim() || null;
    [s.step, s.doing] = ["work", "Your keys are made on this device"];
    const setUp = (picture: string | null, later: boolean) =>
      invoke<{ did: string }>("setup_vault", {
        mnemonic: s.words,
        password: s.password,
        webAgentPubKey: null,
        webEmail: email,
        webUsername: null,
        displayName: name,
        profilePicture: picture,
        hostingModel: "device-hosted",
        // Flowsta could not be reached: the identity is made now, and its
        // account when Flowsta answers. Home says so until then.
        ...(later ? { pendingReconcile: true, pendingRegistration: true } : {}),
      });
    try {
      const made = await invoke<{ profile_picture: string | null }>("register_device_identity", { apiUrl: __API_URL__, mnemonic: s.words, email, displayName: name }).then(
        (reg) => setUp(reg.profile_picture ?? null, false),
        (why) => {
          if (String(why).includes("api_unreachable")) return setUp(null, true);
          throw why;
        },
      );
      await ready(made.did);
    } catch (e) {
      console.error("The identity was not made:", e);
      // About the address, or one would help: back where it is typed, and on from there without the words again.
      const often = !email && /rate_limited|too many/i.test(String(e));
      s.step = often || String(e).includes("email") ? "email" : "check";
      [s.problem, s.wrong] = [setupError(e, { noEmail: !email }), s.step === "email" ? "email" : ""];
    }
  });

  const restore = $(async () => {
    const mnemonic = tidyWords(s.phrase);
    s.flow = "restore";
    const words = wordsProblem(s.phrase);
    const wrong = words ?? passwordProblem(s.password);
    if (wrong) {
      [s.problem, s.wrong] = [wrong, words ? "phrase" : "password"];
      return;
    }
    if (!(await invoke<boolean>("validate_recovery_phrase", { mnemonic }))) {
      [s.problem, s.wrong] = [setupError("Invalid recovery phrase"), "phrase"];
      return;
    }
    [s.step, s.doing] = ["work", "Rebuilding your keys on this device"];
    try {
      interface Known { username: string | null; display_name: string | null; profile_picture: string | null; web_agent_pub_key: string | null }
      // Flowsta not reached: the identity never needed it. Its name and
      // username come back when Flowsta answers.
      const known = await invoke<Known>("restore_device_identity", { apiUrl: __API_URL__, mnemonic }).catch((why) => {
        if (String(why).includes("api_unreachable")) return null;
        throw why;
      });
      const made = await invoke<{ did: string }>("setup_vault", {
        mnemonic,
        password: s.password,
        // An account that moved in has signatures from before, under this key.
        webAgentPubKey: known?.web_agent_pub_key ?? null,
        webEmail: null,
        webUsername: known?.username ?? null,
        displayName: known?.display_name ?? null,
        profilePicture: known?.profile_picture ?? null,
        hostingModel: "device-hosted",
        isRestore: true,
        ...(known ? {} : { pendingReconcile: true }),
      });
      await ready(made.did);
    } catch (e) {
      console.error("The identity was not brought back:", e);
      s.step = "restore";
      if (String(e).includes("unknown_agent_key")) s.older = true;
      else s.problem = setupError(e, { adding: props.mode === "add" });
    }
  });

  const showCode = $(async () => {
    const wrong = passwordProblem(s.password);
    if (wrong) {
      [s.problem, s.wrong] = [wrong, "password"];
      return;
    }
    const { listen } = await import("@tauri-apps/api/event");
    stopListening.value?.();
    [s.code, s.codeSeen] = ["", false];
    try {
      stopListening.value = noSerialize(
        await listen<{ state: string; reason?: string; did?: string }>("pair-status", async ({ payload }) => {
          if (s.step !== "code" && s.step !== "pair") return;
          if (payload.state === "waiting_for_approval") {
            s.codeSeen = true;
            return;
          }
          stopListening.value?.();
          [s.code, s.codeSeen] = ["", false];
          if (payload.state === "done") return ready(payload.did ?? "");
          console.error("This device was not added:", payload.reason);
          s.problem = pairProblem(payload.reason);
        }),
      );
      s.code = await invoke<string>("pair_begin", { apiUrl: __API_URL__, password: s.password });
      s.step = "code";
    } catch (e) {
      console.error("No code:", e);
      stopListening.value?.();
      s.problem = pairProblem(e);
    }
  });

  /** Signed in to the account: which 24 words it is to have. */
  const signedIn = $(async (jwt: string) => {
    [account.jwt, account.phrase, s.older] = [jwt, "", false];
    // Not told: it is taken to have some, and the move checks them.
    s.hasWords = await invoke<{ has_recovery_phrase: boolean }>("check_recovery_phrase_status", { apiUrl: __API_URL__, jwt }).then((r) => r.has_recovery_phrase, () => true);
    [s.words, s.phrase] = ["", ""];
    if (s.hasWords) s.step = "words";
    else await showWords(await invoke<string>("migration_new_phrase", { apiUrl: __API_URL__, jwt, password: account.password }));
  });

  const move = $(async () => {
    [s.step, s.doing] = ["work", movingSays("account")];
    const { listen } = await import("@tauri-apps/api/event");
    const stop = await listen<{ stage: string }>("migration-progress", ({ payload }) => {
      s.doing = movingSays(payload.stage);
    });
    try {
      // With the phrase alone the account's password is one nobody has seen: the Vault gets the one typed for it.
      const own = s.older;
      const words = tidyWords(s.phrase);
      // Asked for only now: this is what takes the old password away.
      if (own && account.phrase !== words) {
        const known = await invoke<{ token: string; password: string }>("phrase_migration_login", { apiUrl: __API_URL__, phrase: words });
        [account.jwt, account.password, account.phrase] = [known.token, known.password, words];
      }
      const moved = await invoke<{ did: string; records_migrated: number; totp_skipped: boolean }>("migrate_custodial_account", {
        apiUrl: __API_URL__,
        jwt: account.jwt,
        password: account.password,
        mnemonic: s.words || tidyWords(s.phrase),
        vaultPassword: own ? s.password : null,
      });
      s.moved = { ownPassword: own, codes: moved.totp_skipped };
      await ready(moved.did);
    } catch (e) {
      console.error("The account did not move:", e);
      const why = String(e);
      const words = /phrase_mismatch|lookup_hash_not_found|export_missing_phrase/.test(why);
      const signIn = why.includes("account_update_unauthorized");
      if (s.older && /no_account_for_phrase|password reset not available|device_hosted_account/i.test(why)) {
        // These words open no account from before the Vault: what was said of them is taken back.
        [s.older, s.flow, s.step] = [false, "restore", "restore"];
      } else if (s.older) {
        if (signIn) account.phrase = "";
        s.step = "confirm";
      } else s.step = signIn ? "signin" : words && !s.words ? "oldphrase" : "confirm";
      s.problem = s.older && signIn ? "It took too long. Choose Move my account again." : setupError(e);
    } finally {
      stop();
    }
  });

  const act = $(async (what: SetupAct) => {
    if (s.busy) return;
    [s.problem, s.wrong] = ["", ""];
    // Always the same press that turns, however it ends.
    s.busy = what;
    try {
      switch (what) {
        case "details": {
          const wrong = passwordProblem(s.password);
          if (wrong) [s.problem, s.wrong] = [wrong, "password"];
          else s.step = "email";
          return;
        }
        case "email":
        case "no-email": {
          if (what === "no-email") s.email = "";
          const wrong = what === "email" ? emailProblem(s.email) : null;
          if (wrong) [s.problem, s.wrong] = [wrong, "email"];
          else if (s.checked) await create();
          else await showWords();
          return;
        }
        case "create": {
          const wrong = firstWrong(s.words, s.asked, s.typed);
          if (wrong >= 0) {
            s.problem = `Word ${s.asked[wrong] + 1} does not match what we showed you.`;
            document.querySelectorAll<HTMLElement>('[data-testid="verify-word"]')[wrong]?.focus();
            return;
          }
          s.checked = true;
          if (s.flow === "move") s.step = "confirm";
          else await create();
          return;
        }
        case "copy":
          await navigator.clipboard.writeText(s.words);
          done.value = "copy";
          setTimeout(() => (done.value = null), 2000);
          return;
        case "save": {
          const { save } = await import("@tauri-apps/plugin-dialog");
          const path = await save({ defaultPath: "flowsta-recovery-phrase.txt", filters: [{ name: "Text", extensions: ["txt"] }] });
          if (!path) return;
          await invoke("write_json_file", { path, content: PHRASE_FILE(s.words) });
          done.value = "save";
          setTimeout(() => (done.value = null), 2000);
          return;
        }
        case "show-code":
          return await showCode();
        case "leave-code":
          stopListening.value?.();
          await invoke("pair_cancel").catch(() => {});
          [s.code, s.codeSeen, s.step] = ["", false, "pair"];
          return;
        case "restore":
          return await restore();
        case "move-by-phrase": {
          // The words alone show whose account it is.
          const wrong = passwordProblem(s.password);
          if (wrong) {
            [s.problem, s.wrong] = [wrong, "password"];
            return;
          }
          [s.words, s.flow, s.step] = ["", "move", "confirm"];
          return;
        }
        case "signin": {
          if (!s.login.trim() || !s.loginPassword) {
            [s.problem, s.wrong] = ["Type your email or username, and your password.", s.login.trim() ? "password" : "login"];
            return;
          }
          const answer = await invoke<SignedIn>("authenticate_web_account", { apiUrl: __API_URL__, emailOrUsername: s.login.trim(), password: s.loginPassword });
          account.password = s.loginPassword;
          if (answer.requires_2fa) [account.halfway, s.digits, s.step] = [answer.temp_token ?? "", "", "twofa"];
          else await signedIn(answer.token ?? "");
          return;
        }
        case "twofa": {
          if (s.digits.trim().length < 6) {
            [s.problem, s.wrong] = ["It takes all 6 digits.", "digits"];
            return;
          }
          const answer = await invoke<SignedIn>("authenticate_2fa", { apiUrl: __API_URL__, tempToken: account.halfway, code: s.digits.trim() });
          return await signedIn(answer.token ?? "");
        }
        case "new-words":
          return await showWords(await invoke<string>("migration_new_phrase", { apiUrl: __API_URL__, jwt: account.jwt, password: account.password }));
        case "old-phrase": {
          const wrong = wordsProblem(s.phrase);
          if (wrong) [s.problem, s.wrong] = [wrong, "phrase"];
          else if (!(await invoke<boolean>("validate_recovery_phrase", { mnemonic: tidyWords(s.phrase) }))) [s.problem, s.wrong] = [setupError("Invalid recovery phrase"), "phrase"];
          else [s.words, s.step] = ["", "confirm"];
          return;
        }
        case "move":
          return await move();
        case "open":
          return await props.onComplete$();
        case "cancel":
          return await props.onCancel$?.();
      }
    } catch (e) {
      console.error(`Setup, ${what}:`, e);
      s.problem = setupError(e);
      if (what === "twofa") s.wrong = "digits";
      if (what === "signin") s.wrong = "password";
    } finally {
      s.busy = "";
      // Back in the field it is about, once it can be typed in again.
      if (s.wrong) setTimeout(() => document.querySelector<HTMLElement>('.v-door-form [aria-invalid="true"]')?.focus(), 50);
    }
  });

  return <Setup s={s} act$={act} adding={props.mode === "add"} invited={invited.value} done={done.value} />;
});
