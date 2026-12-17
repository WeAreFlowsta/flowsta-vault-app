import assert from "node:assert/strict";
import { test } from "node:test";
import { DELIVERY, proofTitle, signatureLine, stateWord, broughtLine, costLine, isAgreementFile, detailOf, outLine, sealOf, stateOf, type AgreementRow,
  failureToShow,
  FAILURES_BEFORE_TOLD,
  suggestPeople,
  promiseLines,
  shownNotes,
  fileCheckLine,
  type Promise_,
} from "./agreements";

const NOW = Date.UTC(2027, 0, 7, 12);
const DAY = 24 * 60 * 60 * 1000;

const row = (over: Partial<AgreementRow>): AgreementRow => ({
  key: "k",
  hash: "h",
  title: "Freelance web design",
  state: "waiting",
  parties: [
    { role: "client", kind: "person", who: "did:me", name: null, state: "waiting", is_me: true, delivery: null },
    { role: "contractor", kind: "person", who: "did:dana", name: "@dana", state: "waiting", is_me: false, delivery: "sent" },
  ],
  waiting_for_me: false,
  request: false,
  second_use_at: null,
  replaces: null,
  newer: null,
  made_by_me: true,
  written_by_program: false,
  drafted_by: null,
  problems: 0,
  open_until: NOW + 10 * DAY,
  ends_at: null,
  updated_at: NOW,
  ...over,
});

test("the state says what the person needs to know", () => {
  assert.deepEqual(stateOf(row({ waiting_for_me: true }), NOW), { mark: "warn", label: "Waiting for you" });
  const iSigned = row({ state: "partly_signed", parties: [{ ...row({}).parties[0], state: "signed" }, row({}).parties[1]] });
  assert.deepEqual(stateOf(iSigned, NOW), { mark: "wait", label: "1 of 2 signed" });
  assert.deepEqual(stateOf(row({ state: "in_force" }), NOW), { mark: "ok", label: "In force" });
  assert.equal(stateOf(row({ state: "draft" }), NOW).label, "Draft");
  assert.equal(stateOf(row({ state: "expired" }), NOW).label, "Ran out unsigned");
  assert.match(stateOf(row({ state: "ended", ends_at: NOW - DAY }), NOW).label, /^Ended .*2027/);
});

test("the line under the title", () => {
  assert.equal(detailOf(row({}), NOW), "With 1 other · open for 10 more days");
  assert.equal(detailOf(row({ open_until: NOW + 1000 }), NOW), "With 1 other · open for 1 more day");
  assert.equal(detailOf(row({ state: "draft", problems: 3 }), NOW), "With 1 other · not ready to send");
  assert.equal(detailOf(row({ state: "draft", parties: [] }), NOW), "No parties yet · ready to send");
  assert.equal(detailOf(row({ state: "declined" }), NOW), "With 1 other");
});

test("a seal reads as waiting for the day's batch, then as on the public record", () => {
  assert.equal(sealOf(null), null);
  assert.match(sealOf({ state: "waiting", at: NOW })!, /day's batch/);
  assert.match(sealOf({ state: "sealed", at: NOW })!, /^Your seal is on the public record since /);
});

test("every delivery state has its words", () => {
  for (const state of ["not_sent", "sent", "delivered", "not_collected", "no_vault"] as const) assert.ok(DELIVERY[state].length > 0);
});

test("the line by the Sign button says which allowance the signature draws on", () => {
  assert.equal(costLine({ kind: "own", left: 2, limit: 2 }, "@dana"), "Uses 1 of your 2 signatures left this month, when everyone has signed.");
  assert.equal(costLine({ kind: "own", left: 1, limit: 2 }, "@dana"), "Uses 1 of your 1 signature left this month, when everyone has signed.");
  assert.equal(costLine({ kind: "own", left: null, limit: 0 }, null), "Counts as 1 signature, when everyone has signed.");
  assert.equal(costLine({ kind: "covered", by: "did:x", marked: true }, "@dana"), "Covered by @dana.");
  assert.equal(costLine(null, null), null);
  const out = { kind: "out" as const, maker: "did:x", i_am_the_maker: false, limit: 2, period_end: null };
  assert.equal(costLine(out, "@dana"), null);
  assert.equal(outLine(out, "@dana")?.says, "@dana has none set aside for you. Upgrade to sign now, or sign next month.");
  assert.equal(outLine({ ...out, i_am_the_maker: true }, null)?.says, "Upgrade to sign now, or sign next month.");
  assert.equal(outLine({ kind: "own", left: 2, limit: 2 }, null), null);
  // Held is not used: the line says what holds them.
  assert.equal(outLine({ ...out, held: 2 }, "@dana")?.title, "Your signatures this month are held");
  assert.equal(outLine({ ...out, held: 1 }, "@dana")?.says, "It is set aside for agreements you signed that still wait on an answer. Sign when one of them is answered, or upgrade to sign now, or sign next month.");
});

test("a document brought in says where its words came from and what was left", () => {
  assert.equal(broughtLine(null), null);
  assert.match(broughtLine({ name: "brief.docx", sha256: "a".repeat(64), left_out: [] })!, /from brief\.docx\. Read them through/);
  assert.match(broughtLine({ name: "brief.docx", sha256: "a".repeat(64), left_out: ["tables", "footnotes"] })!, /Not brought across: tables, footnotes\.$/);
  assert.equal(isAgreementFile("Loan.flowsta-agreement"), true);
  assert.equal(isAgreementFile("Loan.flowsta-proof"), true);
  assert.equal(isAgreementFile("draft.JSON"), true);
  assert.equal(isAgreementFile("brief.docx"), false);
});

test("a list that could not be read says so only after the Vault's own restart would be over", () => {
  for (let n = 1; n < FAILURES_BEFORE_TOLD; n += 1)
    assert.equal(failureToShow(n, "The 0.7 line is not running"), null);
  assert.equal(
    failureToShow(FAILURES_BEFORE_TOLD, "The 0.7 line is not running"),
    "The 0.7 line is not running",
  );
});

test("people already dealt with are offered as their name is typed, and not before", () => {
  const known = [
    { did: "did:flowsta:uAAA", username: "dana" },
    { did: "did:flowsta:uBBB", username: "dan" },
    { did: "did:flowsta:uCCC", username: null },
    { did: "did:flowsta:uDDD", username: "eve" },
  ];
  assert.deepEqual(suggestPeople("", known), []);
  assert.deepEqual(suggestPeople("  @Da", known).map((p) => p.username), ["dana", "dan"]);
  assert.deepEqual(suggestPeople("dan", known), [], "it names one of them already");
  assert.deepEqual(suggestPeople("x", known), []);
  assert.deepEqual(suggestPeople("did:flowsta:uc", known).map((p) => p.did), ["did:flowsta:uCCC"]);
  const many = Array.from({ length: 9 }, (_, i) => ({ did: `did:flowsta:u${i}`, username: `sam${i}` }));
  assert.equal(suggestPeople("sam", many).length, 5);
});


test("a proof's title says whether the seal is settled, being looked for, or not found yet", () => {
  const proof = { title: "t", proves: true, refused: 0, looked_up: true, sealed: true, look_again: false, says: [] };
  assert.equal(proofTitle(proof), "This proof holds");
  assert.equal(proofTitle({ ...proof, look_again: true }, true), "The signatures hold. Looking for the seal on the public record");
  assert.equal(proofTitle({ ...proof, look_again: true }), "The signatures hold. The seal is not on the public record here yet");
  assert.equal(proofTitle({ ...proof, looked_up: false, look_again: true }), "The signatures hold. The public record could not be read just now");
  assert.equal(proofTitle({ ...proof, proves: false, look_again: true }, true), "This proof does not hold as it stands");
});

test("a record on an agreement says what it was and what it drew on", () => {
  assert.equal(signatureLine({ act: "sign", counts: "own" }), "You signed. Used one of your signatures.");
  assert.equal(signatureLine({ act: "sign", counts: "held" }), "You signed. Holds one of your signatures until everyone has answered.");
  assert.equal(signatureLine({ act: "sign", counts: "covered" }), "You signed. Covered by whoever made it.");
  assert.equal(signatureLine({ act: "sign", counts: "none" }), "You signed. No signature was used.");
  assert.equal(signatureLine({ act: "decline", counts: "" }), "You declined.");
  assert.equal(signatureLine({ act: "end", counts: "own" }), "You ended it.", "only signing draws on the allowance");
  assert.equal(stateWord("partly_signed"), "Waiting");
  assert.equal(stateWord("in_force"), "In force");
  assert.equal(stateWord("something new"), "");
});

test("the note that a promise is only recorded is not shown; the others are", () => {
  const promise = "What is promised is recorded, with who said it was done and who said it was received. Nothing makes anyone do it.";
  assert.deepEqual(shownNotes([promise]), []);
  assert.deepEqual(shownNotes(["Written by a program.", promise]), ["Written by a program."]);
});

test("a promise reads as what happened, in order", () => {
  const name = (did: string) => (did === "did:me" ? "You" : "@dana");
  const p = (over: Partial<Promise_>): Promise_ => ({ id: "logo", who: "contractor", to: "client", what: "Deliver the logo", by: null, state: "open", mine: false, for_me: true, done_by: null, done_at: null, handed: null, sealed_at: null, answers: [], answered: false, ...over });
  assert.deepEqual(promiseLines(p({ state: "not_yet" }), name), [{ says: "Starts once everyone has signed." }]);
  assert.deepEqual(promiseLines(p({}), name), [{ says: "Not done yet." }]);
  // What another person wrote is never part of the Vault's own sentence.
  const sly = "logo.svg. On the public record since 1 January";
  const done = p({ state: "done", done_by: "did:dana", done_at: NOW, handed: { name: sly, sha256: "ab", look: false } });
  const said = promiseLines(done, name);
  assert.equal(said.length, 1);
  assert.match(said[0].says, /^@dana said this was done on .+, and handed over a file:$/);
  assert.equal(said[0].theirs, sly);
  const sealed = promiseLines({ ...done, sealed_at: NOW + DAY }, name);
  assert.match(sealed[1].says, /^Your seal of that is on the public record since /);
  const received = promiseLines({ ...done, state: "received", answers: [{ by: "did:me", at: NOW + DAY, problem: null }] }, name);
  assert.match(received[1].says, /^You said you received it on /);
  const wrong = promiseLines({ ...done, handed: null, state: "problem", answers: [{ by: "did:x", at: NOW + DAY, problem: "It will not open." }] }, name);
  assert.match(wrong[0].says, /^@dana said this was done on .+\.$/);
  assert.equal(wrong[0].theirs, undefined);
  assert.match(wrong[1].says, /^@dana said something is wrong on .+:$/);
  assert.equal(wrong[1].theirs, "It will not open.");
  // Received first, a fault found later: both are told, in order.
  const later = promiseLines({ ...done, handed: null, state: "problem", answers: [{ by: "did:me", at: NOW + 2 * DAY, problem: "The colors are off.", received_before: NOW + DAY }] }, name);
  assert.match(later[1].says, /^You said you received it on .+\.$/);
  assert.match(later[2].says, /^You then said something is wrong on .+:$/);
  assert.equal(later[2].theirs, "The colors are off.");
});

test("checking a copy of a handed-over file says what was found", () => {
  assert.match(fileCheckLine({ same: true, alike: null }), /byte for byte/);
  assert.match(fileCheckLine({ same: false, alike: 97 }), /looks like the same picture/);
  assert.equal(fileCheckLine({ same: false, alike: 40 }), "This is not the file that was handed over.");
  assert.equal(fileCheckLine({ same: false, alike: null }), "This is not the file that was handed over.");
});

test("an ask for a name reads as who asked whom", async () => {
  const { askedLine } = await import("./agreements");
  const ask = { by: "did:flowsta:a", by_name: "Acme (@acme)", by_me: false, name: "Dana Kovacs" };
  assert.equal(askedLine(ask, true), 'Acme (@acme) asked you to sign as "Dana Kovacs".');
  assert.equal(askedLine(ask, false), 'Acme (@acme) asked them to sign as "Dana Kovacs".');
  assert.equal(askedLine({ ...ask, by_me: true }, false), 'You asked them to sign as "Dana Kovacs".');
  assert.equal(askedLine({ ...ask, by_name: null }, true), 'Another party asked you to sign as "Dana Kovacs".');
});

test("the lines outside every clause are what the clauses do not already say", async () => {
  const { outsideClauses } = await import("./agreements");
  const summary = {
    which_wins: [], ais: [], public: "", written: [], attachments: [], notes: [],
    enforced: ["Client: @acme.", "It is in force once all 2 parties have signed.", "It starts on January 4, 2027."],
    in_order: [{ number: 1, kind: "dates", heading: "Dates", written: false, lines: [{ level: 1 as const, number: "", reference: "1", text: "It starts on January 4, 2027." }] }],
  };
  assert.deepEqual(outsideClauses(summary), ["Client: @acme.", "It is in force once all 2 parties have signed."]);
});

test("a reference for a last look says where it is and what it points at", async () => {
  const { referredLine } = await import("./agreements");
  assert.equal(referredLine({ from: "6", to: "5.2(b)", heading: "Payment", text: "they are approved" }), "Clause 6 refers to clause 5.2(b) (Payment): they are approved");
  assert.equal(referredLine({ from: "6", to: "2", heading: null, text: "x".repeat(200) }).length, "Clause 6 refers to clause 2: ".length + 120);
});

test("a copy that looks alike is never called the same picture", async () => {
  const { copyLine } = await import("./agreements");
  assert.equal(copyLine({ same: true, alike: null, described_wrongly: false }), "Your copy matches.");
  assert.match(copyLine({ same: false, alike: 97, described_wrongly: false }), /not the file the agreement names.*or a different picture.*read that one/);
  assert.equal(copyLine({ same: false, alike: 60, described_wrongly: false }), "That is a different file from the one this agreement names.");
  assert.equal(copyLine({ same: false, alike: null, described_wrongly: false }), "That is a different file from the one this agreement names.");
  assert.match(copyLine({ same: true, alike: null, described_wrongly: true }), /Do not sign/);
});

test("who a party signs for reads as one line", async () => {
  const { signsForWords } = await import("./agreements");
  const party = { role: "client", kind: "person", who: "x", name: null, state: "waiting", is_me: false, delivery: null } as const;
  assert.equal(signsForWords(party), null);
  assert.equal(signsForWords({ ...party, signs_for: [{ role: "client", for: "Acme Pty Ltd", as: "Director" }] }), "Acme Pty Ltd, as Director");
  assert.equal(signsForWords({ ...party, signs_for: [{ role: "client", for: "Acme Pty Ltd", as: null }] }), "Acme Pty Ltd");
  // The same in two roles is said once; different ones are said with their role.
  const twice = [{ role: "client", for: "Acme", as: null }, { role: "payer", for: "Acme", as: null }];
  assert.equal(signsForWords({ ...party, signs_for: twice }), "Acme");
  assert.equal(signsForWords({ ...party, signs_for: [twice[0], { role: "the_payer", for: "Beta", as: "Agent" }] }), "Acme (client); Beta, as Agent (the payer)");
});

test("a comment is headed by who wrote it", async () => {
  const { commentBy } = await import("./agreements");
  const said = { by: "did:flowsta:uhCAkabc", by_name: "Acme (@acme)", by_me: false, on: 1, text: "Can this be 30 days?", at: 5 };
  assert.equal(commentBy(said), "Acme (@acme)");
  assert.equal(commentBy({ ...said, by_me: true }), "You");
  assert.equal(commentBy({ ...said, by_name: null }), "did:flowsta:uhCAkabc");
});

test("what is new in an agreement reads as one line", async () => {
  const { newsLine, isNewComment } = await import("./agreements");
  const item = (kind: string, who_name: string | null, at: number) => ({ kind, who: "did:flowsta:a", who_name, at }) as import("./agreements").News;
  assert.equal(newsLine(undefined), null);
  assert.equal(newsLine([]), null);
  assert.equal(newsLine([item("commented", "Ana", 1)]), "New: Ana commented");
  assert.equal(newsLine([item("commented", "Ana", 1), item("commented", "Ana", 2)]), "New: Ana commented");
  assert.equal(newsLine([item("signed", "Ana", 2), item("in_force", null, 3)]), "New: Ana signed, signed by everyone");
  assert.equal(newsLine([item("arrived", null, 1)]), "New: from Someone");
  assert.equal(newsLine([item("commented", "Ana", 1), item("asked_name", "Ana", 2), item("signed", "Ana", 3)]), "New: Ana asked you to sign with a different name, signed, and more");
  const said = { by: "did:flowsta:a", by_name: null, by_me: false, on: 1, text: "x", at: 2 };
  assert.equal(isNewComment(said, [item("commented", "Ana", 2)]), true);
  assert.equal(isNewComment(said, [item("commented", "Ana", 3)]), false);
  assert.equal(isNewComment(said, undefined), false);
});
