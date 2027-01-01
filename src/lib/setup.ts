/**
 * Setting up: the steps and what stands at each, what a password needs, and
 * what is said when something does not work. The pages are in
 * ~/components/door/setup; what each press does is in SetupWizard.
 */
import { isValidEmail } from "~/lib/email";
import { checkVaultPassword } from "~/lib/password-strength";

/** What the person came for. A phrase of an older account turns "restore" into "move". */
export type SetupFlow = "create" | "restore" | "pair" | "move";

export type SetupStep =
  | "start"
  // A new identity.
  | "details"
  | "email"
  | "phrase"
  | "check"
  // One the person has already.
  | "have"
  | "pair"
  | "code"
  | "restore"
  // An account from before the Vault.
  | "signin"
  | "twofa"
  | "words"
  | "oldphrase"
  | "confirm"
  // The end of each.
  | "work"
  | "ready";

export interface SetupState {
  step: SetupStep;
  flow: SetupFlow;
  /** The press that is being worked on: it turns, and the others wait. */
  busy: string;
  problem: string;
  /** The field it is about: marked, and the cursor goes back there. */
  wrong: "" | "password" | "email" | "phrase" | "login" | "digits";
  name: string;
  email: string;
  /** For the Vault on this device: typed once, in whichever way in. */
  password: string;
  /** The 24 words made here, which three are asked for, and what was typed for them. */
  words: string;
  asked: number[];
  typed: string[];
  /** They were typed back rightly: a later step can go wrong without asking for them again. */
  checked: boolean;
  /** The 24 words the person has already. */
  phrase: string;
  /** Those belong to an account from before the Vault. */
  older: boolean;
  code: string;
  /** The code was typed on the other device. */
  codeSeen: boolean;
  login: string;
  loginPassword: string;
  digits: string;
  /** The older account has 24 words already. */
  hasWords: boolean;
  /** What is being done right now. */
  doing: string;
  who: { id: string; name: string } | null;
  /** An account moved in; `ownPassword`: the Vault has a password chosen here, not the account's. `codes`: it had two-factor codes, which stay behind. */
  moved: { ownPassword: boolean; codes?: boolean } | null;
}

export const newSetup = (step: SetupStep = "start"): SetupState => ({
  step,
  flow: step === "start" ? "create" : "restore",
  busy: "",
  problem: "",
  wrong: "",
  name: "",
  email: "",
  password: "",
  words: "",
  asked: [],
  typed: ["", "", ""],
  checked: false,
  phrase: "",
  older: false,
  code: "",
  codeSeen: false,
  login: "",
  loginPassword: "",
  digits: "",
  hasWords: true,
  doing: "",
  who: null,
  moved: null,
});

/**
 * The person goes one way in. What another way left behind goes with it:
 * the words of an older account must never become a new identity's, nor the
 * password typed for one way be used for another.
 */
export function begin(s: SetupState, flow: SetupFlow): void {
  if (s.flow !== flow) Object.assign(s, { words: "", asked: [], typed: ["", "", ""], checked: false, older: false, hasWords: true, digits: "" });
  Object.assign(s, { flow, problem: "", wrong: "" });
}

/** How far along: which of how many bars are full. The two short ways in have none. */
export function bars(step: SetupStep, flow: SetupFlow): [number, number] | null {
  if (["start", "have", "pair", "code", "restore"].includes(step)) return null;
  if (flow === "create") return [step === "details" ? 1 : step === "email" ? 2 : step === "ready" ? 4 : 3, 4];
  if (flow === "move") return [step === "signin" || step === "twofa" ? 1 : step === "ready" ? 3 : 2, 3];
  return null;
}

/** The picture is large where little is asked, and stands back where something is filled in. */
export const largePicture = (step: SetupStep): boolean => ["start", "have", "work", "ready"].includes(step);

/** The line under a new password, and how many of its three bars are full. */
export function strengthOf(password: string): { bars: 0 | 1 | 2 | 3; says: string } {
  const check = checkVaultPassword(password);
  if (!password) return { bars: 0, says: "At least 10 characters" };
  if (check.valid) return check.strength === 3 ? { bars: 3, says: "Strong" } : { bars: 2, says: "Good" };
  return { bars: 1, says: check.label === "Too short" ? "At least 10 characters" : check.label === "Too weak" ? "Add capitals, numbers or symbols, or make it 16 characters" : "Too easy to guess" };
}

/** Why this password will not do; null when it will. */
export function passwordProblem(password: string): string | null {
  const check = checkVaultPassword(password);
  if (check.valid) return null;
  if (!password) return "Choose a password for this Vault.";
  if (check.label === "Too short") return "The password needs at least 10 characters.";
  if (check.label === "Too weak") return "Add capitals, numbers or symbols, or make the password 16 characters or longer.";
  return "That password is too easy to guess. Choose another.";
}

/** 24 words as they are used: small letters, one space between. */
export const tidyWords = (typed: string): string => typed.trim().toLowerCase().replace(/\s+/g, " ");

export function wordCount(typed: string): string {
  const count = tidyWords(typed).split(" ").filter(Boolean).length;
  return count ? `${count} of 24 words` : "";
}

export function wordsProblem(typed: string): string | null {
  return tidyWords(typed).split(" ").filter(Boolean).length === 24 ? null : "It takes all 24 words.";
}

/** Three of the 24, in order. `random` gives a number from 0 up to 1. */
export function pickAsked(random: () => number = Math.random): number[] {
  const picks = new Set<number>();
  while (picks.size < 3) picks.add(Math.floor(random() * 24));
  return [...picks].sort((a, b) => a - b);
}

/** Which of the asked words is not the one that was shown; -1 when all are. */
export function firstWrong(words: string, asked: number[], typed: string[]): number {
  const shown = words.split(" ");
  return asked.findIndex((at, i) => tidyWords(typed[i] ?? "") !== shown[at]);
}

export const emailProblem = (typed: string): string | null => (isValidEmail(typed) ? null : "Check your email address.");

const UNREACHED = "Flowsta could not be reached. Check your connection and try again.";
const NOT_WORDS = "Those are not the 24 words of a recovery phrase. Check each word.";

/** What the Vault or Flowsta answered, in the person's words. A code is never shown. */
export function setupError(why: unknown, now: { adding?: boolean; noEmail?: boolean } = {}): string {
  const text = String(why).replace(/^Error:\s*/, "");
  const has = (part: string) => text.includes(part);
  if (has("email_already_registered") || has("email_taken")) return "This address has an identity already. Use a different one, or go back to the start and bring that one here.";
  if (has("agent_key_already_registered")) return "This identity exists already. Go back to the start and choose I already have one.";
  if (has("account_blocked")) return "This account is blocked. Write to Flowsta for help.";
  if (has("rate_limited") || /too many/i.test(text)) return now.noEmail ? "That was tried too often from this network. Add an email, or try again tomorrow." : "That was tried too often from this network. Wait an hour and try again.";
  if (has("vault_update_required") || has("device_not_registered") || has("approval_required")) return "This device could not be added just now. Use another of your devices, or try again in a few minutes.";
  if (has("not_device_hosted")) return `These words belong to a flowsta.com account made before the Vault. ${now.adding ? "It moves in on a device with no identity on it yet." : "Go back to the start and choose Move it into this Vault."}`;
  if (has("no_account_for_phrase") || has("unknown_agent_key")) return "Flowsta knows no identity and no account with these words. Check each word.";
  if (has("phrase_mismatch")) return "These are not the words this account has. Check each word, or make new ones.";
  if (has("lookup_hash_not_found") || has("export_missing_phrase")) return "This account’s words have to be made again before it can move. Choose Make new words.";
  if (/password reset not available/i.test(text)) return "These words cannot move the account by themselves. Go back to the start, choose Move it into this Vault, and sign in with your password.";
  if (/invalid credentials|invalid email or password/i.test(text)) return "That is not the right email, username or password. Check them and try again.";
  if (/invalid 2fa code/i.test(text)) return "That is not the code. Type the one your app shows now.";
  if (/2fa session/i.test(text)) return "That took too long. Go back and sign in again.";
  if (has("account_update_unauthorized")) return "The sign-in ran out while it waited. Sign in again.";
  if (has("device_hosted_account") || /signs in with flowsta vault|lives in your flowsta vault/i.test(text)) return "This account has moved into a Vault already. Go back to the start and choose I already have one.";
  if (/invalid recovery phrase|key derivation/i.test(text)) return NOT_WORDS;
  if (/api_unreachable|failed to reach|error sending request|timed out/i.test(text)) return UNREACHED;
  return /[a-z]_[a-z]|\[\d{3}\]|os error|http|[({:]|^[a-z]+$/i.test(text) && !/clock/i.test(text) ? "That did not work. Try again in a moment." : text;
}

/** Why adding this device from another one stopped. */
export function pairProblem(why: unknown): string {
  const text = String(why);
  if (text.includes("code_mismatch")) return "That was not the code. Get a new one and type it again.";
  if (text.includes("pair_closed")) return "It was stopped on your other device.";
  if (text.includes("pair_timeout") || text.includes("mailbox_gone")) return "The code was not used in time. Get a new one.";
  if (text.includes("already in this Vault")) return "That identity is on this device already.";
  const said = setupError(why);
  return said === UNREACHED ? "Flowsta could not be reached. Check your connection, or use your recovery phrase." : said;
}

/** What moving an account is doing, by the stage the Vault says it is at. */
export function movingSays(stage: string): string {
  switch (stage) {
    case "account":
      return "Checking your account";
    case "export":
      return "Fetching your data from Flowsta";
    case "decrypt":
      return "Opening your data on this device";
    case "link":
      return "Adding this device to your identity";
    case "import":
      return "Moving your data into your Vault";
    case "backup":
      return "Keeping a copy on this device";
    case "updating":
      return "Bringing your account up to date";
    case "flip":
    case "done":
      return "Switching your account to this device";
    default:
      return "Making your Vault on this device";
  }
}

/** Under the name, once it is done. */
export function readySays(s: Pick<SetupState, "flow">): string {
  if (s.flow === "create") return "This is your pattern. It is made from your identity and stands beside your name on everything you sign.";
  if (s.flow === "restore") return "Your signatures come back over the next few minutes, and you can use your Vault while they do. What is private comes from another of your devices, or from an export.";
  if (s.flow === "pair") return "This is one of your devices now. Your private data arrives from your other device while both are on.";
  return "Your account lives in this Vault now. You sign in everywhere else by saying yes here.";
}

export function readyTitle(s: Pick<SetupState, "flow" | "who">): string {
  const name = s.who?.name;
  if (s.flow === "create") return name || "This is you";
  return name ? `Welcome back, ${name}` : "Welcome back";
}
