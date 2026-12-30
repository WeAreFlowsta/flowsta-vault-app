import assert from "node:assert/strict";
import { test } from "node:test";
import { emptyOnes, identityOf, problemLine, templateStart, movedTo, nextRole, BLOCKS, promiseId, dayText, fromDocument, moved, momentOf, needsWins, newSection, placed, roleName, rolesOf, sentenceOf, toDocument } from "./builder";

const ME = "did:flowsta:uhCAkAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const DANA = "did:flowsta:uhCAkBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";

const document = () => ({
  format: "flowsta.agreement.v1",
  title: "Freelance web design",
  made_by: ME,
  attachments: [{ name: "brief.pdf", sha256: "a".repeat(64) }],
  if_words_and_rules_disagree: "rules",
  blocks: [
    { block: "parties", roles: { client: [ME], contractor: [{ person: DANA }], helper: [{ open: "A designer" }], backer: [{ team: "b".repeat(64) }] }, signing_order: ["client", "contractor"] },
    { block: "clause", heading: "The work", text: "Dana delivers the site design." },
    { block: "dates", from: "2027-01-10T09:00:00+02:00", until: "2027-06-30T17:00:00+02:00" },
    { block: "review", every_days: 90 },
    { block: "ending", who: ["client", "contractor"], needed: 1, notice_days: 14 },
    { block: "ais", named: [{ name: "Scribe", answers_to: ME, may: "Draft the weekly notes.", until: "2027-06-30T17:00:00Z" }] },
    { block: "payment", text: "Paid in three parts." },
  ],
});

test("a document opened in the builder and saved untouched is the same document", () => {
  const doc = document();
  assert.deepEqual(toDocument(fromDocument(doc), doc), doc);
});

test("the builder shows people, words and rules, and carries the rest through", () => {
  const draft = fromDocument(document());
  assert.equal(draft.title, "Freelance web design");
  assert.equal(draft.public, "sealed");
  assert.equal(draft.wins, "rules");
  assert.deepEqual(draft.people.map((p) => [p.role, p.kind]), [["client", "person"], ["contractor", "person"], ["helper", "open"], ["backer", "other"]]);
  assert.deepEqual(draft.sections.map((s) => s.kind), ["words", "dates", "review", "ending", "ais", "other"]);
  assert.deepEqual(rolesOf(draft), ["client", "contractor", "helper", "backer"]);
});

test("an edit changes what it touches and nothing else", () => {
  const doc = document();
  const draft = fromDocument(doc);
  draft.title = "  Web design, phase two ";
  draft.public = "none";
  const words = draft.sections[0];
  if (words.kind === "words") words.text = "Dana delivers it in three stages.";
  const dates = draft.sections[1];
  if (dates.kind === "dates") dates.until = { ...dates.until, date: "2027-07-31" };
  const out = toDocument(draft, doc) as any;
  assert.equal(out.title, "Web design, phase two");
  assert.equal(out.public, "none");
  assert.equal(out.made_by, ME);
  assert.deepEqual(out.attachments, doc.attachments);
  assert.equal(out.blocks[1].text, "Dana delivers it in three stages.");
  assert.equal(out.blocks[2].from, "2027-01-10T09:00:00+02:00", "a date left alone keeps its moment");
  assert.match(out.blocks[2].until, /^2027-07-31T23:59:59(Z|[+-]\d\d:\d\d)$/, "a date picked ends with its day");
  assert.deepEqual(out.blocks[5], doc.blocks[5]);
});

test("what is left empty is left out, and an ending names only roles that exist", () => {
  const draft = fromDocument({ title: "A loan", blocks: [] });
  draft.people = [
    { role: "Lender", kind: "person", who: ME },
    { role: "The Borrower!", kind: "open", who: "" },
    { role: "", kind: "person", who: DANA },
    { role: "witness", kind: "person", who: "  " },
  ];
  draft.sections = [newSection("words", draft), newSection("dates", draft), { kind: "review", everyDays: "soon" }, { kind: "ending", who: ["lender", "nobody"], noticeDays: "", needed: undefined }];
  const out = toDocument(draft, {}) as any;
  assert.deepEqual(out.blocks, [
    { block: "parties", roles: { lender: [ME], the_borrower: [{ open: "The other party" }] } },
    { block: "ending", who: ["lender"], notice_days: 0 },
  ]);
  assert.equal(out.format, "flowsta.agreement.v1");
  assert.equal("if_words_and_rules_disagree" in out, false, "rules alone: nothing to disagree with");
  assert.equal("public" in out, false, "sealed is the default and is not written");
});

test("a draft with words and rules says which wins", () => {
  const draft = fromDocument({ title: "x", blocks: [{ block: "parties", roles: { a: [ME] } }] });
  assert.equal(needsWins(draft), false);
  draft.sections = [{ kind: "words", heading: "", text: "Something." }];
  assert.equal(needsWins(draft), false);
  draft.sections.push({ kind: "review", everyDays: "30" });
  assert.equal(needsWins(draft), true);
  assert.equal((toDocument(draft, {}) as any).if_words_and_rules_disagree, "rules", "the rules win unless it is changed");
  draft.wins = "words";
  const said = toDocument(draft, {});
  assert.equal((said as any).if_words_and_rules_disagree, "words");
  assert.equal(fromDocument(said).wins, "words", "a document that says the words win keeps saying so");
});

test("a role's name is put in the format's form", () => {
  assert.equal(roleName("The Client"), "the_client");
  assert.equal(roleName("  2nd  signer "), "nd_signer");
  assert.equal(roleName("contractor"), "contractor");
  assert.equal(roleName("!!!"), "");
  assert.equal(roleName("a".repeat(60)).length, 40);
});

test("a section moves one place and stops at the ends", () => {
  assert.deepEqual(moved(["a", "b", "c"], 0, 1), ["b", "a", "c"]);
  assert.deepEqual(moved(["a", "b", "c"], 2, -1), ["a", "c", "b"]);
  assert.deepEqual(moved(["a", "b", "c"], 0, -1), ["a", "b", "c"]);
  assert.deepEqual(moved(["a", "b", "c"], 2, 1), ["a", "b", "c"]);
});

test("a date that is not a date is no moment", () => {
  assert.equal(momentOf({ date: "", moment: null }, false), null);
  assert.equal(momentOf({ date: "next week", moment: null }, false), null);
  assert.match(momentOf({ date: "2027-03-01", moment: null }, false)!, /^2027-03-01T00:00:00(Z|[+-]\d\d:\d\d)$/);
});

test("covering everyone is the draft's to say; any other cover is the Vault's to write", () => {
  const draft = fromDocument(document());
  assert.equal(draft.coverEveryone, false);
  draft.coverEveryone = true;
  const out = toDocument(draft, document()) as any;
  // Four people in the document: three besides the maker.
  assert.deepEqual(out.cover, { when: "always", up_to: 3 });
  assert.equal(fromDocument(out).coverEveryone, true);
  // A cover for a signer who has run out is not kept from a draft: the Vault writes it at sending.
  const programs = { ...document(), cover: { when: "signer_is_out", up_to: 500 } };
  assert.equal("cover" in toDocument(fromDocument(programs), programs), false);
});

test("changing, witnesses and AIs are written as the format takes them, and an empty one is left out", () => {
  const draft = fromDocument({ format: "flowsta.agreement.v1", title: "A loan", blocks: [{ block: "parties", roles: { lender: [ME], borrower: [DANA] } }] });
  draft.sections = [newSection("changing", draft), newSection("witnesses", draft), newSection("ais", draft)];
  // Nothing typed in the witnesses and the AI: only the changing rule is written.
  assert.deepEqual((toDocument(draft, {}) as any).blocks.slice(1), [{ block: "changing", who: ["lender", "borrower"] }]);

  const [changing, witnesses, ais] = draft.sections;
  if (changing.kind === "changing") {
    changing.who = ["lender", "nobody"];
    changing.needed = 1;
  }
  if (witnesses.kind === "witnesses") witnesses.who = [` ${DANA} `, ""];
  if (ais.kind === "ais") ais.named = [{ name: " Scribe ", ai: "", answersTo: ME, may: "Draft the weekly notes.", until: { date: "2027-06-30", moment: null } }, { name: "", ai: "", answersTo: "", may: "", until: { date: "", moment: null } }];
  const out = (toDocument(draft, {}) as any).blocks.slice(1);
  assert.deepEqual(out[0], { block: "changing", who: ["lender"], needed: 1 });
  assert.deepEqual(out[1], { block: "witnesses", who: [DANA] });
  assert.equal(out[2].named.length, 1);
  assert.deepEqual(Object.keys(out[2].named[0]), ["name", "answers_to", "may", "until"]);
  assert.match(out[2].named[0].until, /^2027-06-30T23:59:59/);
  assert.equal(needsWins(draft), false, "rules alone need no word on which wins");
});

test("a changing rule a program wrote keeps what the builder does not show", () => {
  const block = { block: "changing", who: ["lender", "borrower"], needed: "all", to_tighten: { who: ["lender"], needed: 1 } };
  const doc = { format: "flowsta.agreement.v1", title: "A loan", blocks: [{ block: "parties", roles: { lender: [ME], borrower: [DANA] } }, block] };
  assert.deepEqual(toDocument(fromDocument(doc), doc), doc);
});

test("each block reads as one sentence while the agreement is made", () => {
  const name = (who: string) => (who === DANA ? "Dana" : who);
  const none = { date: "", moment: null };
  assert.equal(dayText("2027-03-01"), "March 1, 2027");
  assert.equal(dayText("soon"), "");
  assert.equal(sentenceOf({ kind: "words", heading: "", text: "" }, name), "Nothing written here yet.");
  assert.equal(sentenceOf({ kind: "words", heading: "Scope", text: " A logo. " }, name), "Scope: A logo.");
  assert.equal(sentenceOf({ kind: "dates", from: none, until: none }, name), "No dates are chosen yet.");
  assert.equal(
    sentenceOf({ kind: "dates", from: { date: "2027-01-10", moment: null }, until: { date: "2027-03-01", moment: null } }, name),
    "It starts on January 10, 2027 and ends on March 1, 2027.",
  );
  assert.equal(sentenceOf({ kind: "dates", from: none, until: { date: "2027-03-01", moment: null } }, name), "It ends on March 1, 2027.");
  assert.equal(sentenceOf({ kind: "review", everyDays: "365" }, name), "Everyone looks at it again every year.");
  assert.equal(sentenceOf({ kind: "review", everyDays: "90" }, name), "Everyone looks at it again every 90 days.");
  assert.equal(sentenceOf({ kind: "review", everyDays: "" }, name), "How often it is looked at again is not set yet.");
  assert.equal(
    sentenceOf({ kind: "ending", who: ["client", "the_contractor"], noticeDays: "14", needed: undefined }, name),
    "The client or the contractor can end it, with 14 days' notice.",
  );
  assert.equal(sentenceOf({ kind: "ending", who: ["client"], noticeDays: "0", needed: undefined }, name), "The client can end it, at any time.");
  assert.equal(sentenceOf({ kind: "ending", who: [], noticeDays: "0", needed: undefined }, name), "Nobody who can end it is named yet.");
  assert.equal(
    sentenceOf({ kind: "changing", who: ["client", "contractor"], needed: undefined, toTighten: undefined }, name),
    "A change needs the client and the contractor to sign.",
  );
  assert.equal(
    sentenceOf({ kind: "changing", who: ["owner"], needed: 2, toTighten: undefined }, name),
    "A change needs 2 of the owner to sign.",
  );
  assert.equal(sentenceOf({ kind: "witnesses", who: [""] }, name), "No observer is named yet.");
  assert.equal(sentenceOf({ kind: "witnesses", who: [DANA] }, name), "Dana is told of every change and does not sign.");
  assert.equal(sentenceOf({ kind: "other", block: { block: "keeping_and_deleting" } }, name), "keeping and deleting, kept as written.");
});

test("the stack of blocks: every kind the builder edits, and a block put in where it was dropped", () => {
  assert.deepEqual(BLOCKS.map((block) => block.kind).sort(), ["ais", "changing", "dates", "definitions", "ending", "promise", "review", "table", "witnesses", "words"]);
  assert.ok(BLOCKS.every((block) => block.once === (block.kind !== "words" && block.kind !== "promise" && block.kind !== "table")));
  assert.deepEqual(placed(["a", "b"], "x", 0), ["x", "a", "b"]);
  assert.deepEqual(placed(["a", "b"], "x", 1), ["a", "x", "b"]);
  assert.deepEqual(placed(["a", "b"], "x", null), ["a", "b", "x"]);
  assert.deepEqual(placed(["a", "b"], "x", 9), ["a", "b", "x"]);
});

test("a promise: its sentence, its name in the document, and there and back", () => {
  const name = (who: string) => who;
  const none = { date: "", moment: null };
  const logo = { kind: "promise" as const, id: "", who: "contractor", to: "client", what: "Deliver the logo as a vector file.", by: { date: "2027-02-01", moment: null } };
  assert.equal(sentenceOf(logo, name), "The contractor is to: Deliver the logo as a vector file, for the client, by February 1, 2027.");
  assert.equal(sentenceOf({ ...logo, to: "", by: none }, name), "The contractor is to: Deliver the logo as a vector file.");
  assert.equal(sentenceOf({ ...logo, what: " " }, name), "What is promised is not said yet.");
  assert.equal(promiseId("Deliver the logo!", []), "deliver_the_logo");
  assert.equal(promiseId("Deliver the logo!", ["deliver_the_logo"]), "deliver_the_logo_2");
  assert.equal(promiseId("???", []), "promise");
  assert.ok(/^[a-z0-9_]{1,40}$/.test(promiseId("x".repeat(90), ["x".repeat(36)])));

  const draft = fromDocument(document());
  // A new promise opens with the second role doing it for the first.
  const fresh = newSection("promise", draft);
  assert.deepEqual(fresh.kind === "promise" && [fresh.who, fresh.to], ["contractor", "client"]);
  draft.sections.push(logo, { ...logo, by: none }, { ...logo, what: "" });
  const written = toDocument(draft, document());
  const promises = (written.blocks as { block: string; id?: string; by?: string; to?: string }[]).filter((b) => b.block === "promise");
  assert.deepEqual(promises.map((p) => p.id), ["deliver_the_logo_as_a_vector_file", "deliver_the_logo_as_a_vector_file_2"], "one with nothing written is left out, and each has its own name");
  assert.ok(promises[0].by?.startsWith("2027-02-01T23:59:59") && promises[1].by === undefined);
  const back = fromDocument(written).sections.filter((section) => section.kind === "promise");
  assert.equal(back.length, 2);
  assert.deepEqual(back[0].kind === "promise" && [back[0].id, back[0].who, back[0].to, back[0].what], ["deliver_the_logo_as_a_vector_file", "contractor", "client", "Deliver the logo as a vector file."]);
});

test("a block dragged to a place lands before what was there", () => {
  assert.deepEqual(movedTo(["a", "b", "c", "d"], 0, 2), ["b", "a", "c", "d"]);
  assert.deepEqual(movedTo(["a", "b", "c", "d"], 3, 0), ["d", "a", "b", "c"]);
  assert.deepEqual(movedTo(["a", "b", "c", "d"], 1, 4), ["a", "c", "d", "b"]);
  // Dropped on itself, or just after itself, it stays where it is.
  const list = ["a", "b", "c"];
  assert.equal(movedTo(list, 1, 1), list);
  assert.equal(movedTo(list, 1, 2), list);
  assert.equal(movedTo(list, 9, 0), list);
});

test("one more person gets a part with a name of its own", () => {
  assert.equal(nextRole(["first_party", "second_party"]), "third_party");
  assert.equal(nextRole(["client", "contractor"]), "third_party");
  assert.equal(nextRole(["client", "contractor", "third_party"]), "fourth_party");
  assert.equal(nextRole(["a", "third_party"]), "fourth_party");
  assert.equal(nextRole(Array.from({ length: 10 }, (_, i) => `r${i}`)), "party_11");
});

test("an identity is taken whole or as its key alone, and a username is not one", () => {
  const key = "uhCAk" + "aB3_-".repeat(9) + "abc";
  assert.equal(identityOf(`did:flowsta:${key}`), `did:flowsta:${key}`);
  assert.equal(identityOf(`  ${key} `), `did:flowsta:${key}`);
  assert.equal(identityOf("@ana"), null);
  assert.equal(identityOf("uhcak"), null);
  assert.equal(identityOf(key.slice(0, 40)), null, "a key cut short is not an identity");
});

test("what the check says is put in the words of the screen", () => {
  const doc = { blocks: [{ block: "parties" }, { block: "ais", named: [{}] }, { block: "clause" }] };
  assert.equal(problemLine({ at: "blocks[1].named[0].until", says: "is missing." }, doc), "AIs named in it: the end date is missing.");
  assert.equal(problemLine({ at: "blocks[2].text", says: "is too long." }, doc), "Words: what is written is too long.");
  assert.equal(problemLine({ at: "title", says: "is empty." }, doc), "The title is empty.");
  assert.equal(problemLine({ at: "", says: "Something." }, doc), "Something.");
});

test("a block with nothing filled in is named with what it wants", () => {
  const draft = fromDocument({ title: "x", blocks: [{ block: "parties", roles: { a: [ME], b: [DANA] } }] });
  draft.sections = [newSection("promise", draft), newSection("words", draft), newSection("dates", draft), newSection("ending", draft)];
  assert.deepEqual(emptyOnes(draft).map((line) => line.split(":")[0]), ["A promise", "Words", "Dates"], "ending starts filled in");
  (draft.sections[0] as any).what = "Deliver it";
  assert.equal(emptyOnes(draft).length, 2);
});

test("each template opens with the blocks its kind of agreement has", () => {
  const start = (template: string, roles: [string, string], blocks: unknown[] = []) => {
    const draft = fromDocument({ title: "x", blocks: [{ block: "parties", roles: { [roles[0]]: [ME], [roles[1]]: [DANA] } }, ...blocks] });
    draft.sections = templateStart(template, draft);
    return draft;
  };
  const loan = start("loan", ["lender", "borrower"]);
  assert.deepEqual(loan.sections.map((s) => s.kind), ["promise", "words"]);
  assert.deepEqual([(loan.sections[0] as any).who, (loan.sections[0] as any).to], ["borrower", "lender"]);
  const work = start("contractor", ["client", "contractor"], [{ block: "ending", who: ["client", "contractor"], notice_days: 14 }]);
  assert.deepEqual(work.sections.map((s) => s.kind), ["promise", "dates", "ending"]);
  assert.deepEqual(emptyOnes(work).map((l) => l.split(":")[0]), ["A promise", "Dates"]);
  const quiet = start("confidentiality", ["discloser", "recipient"]);
  assert.deepEqual(quiet.sections.map((s) => s.kind), ["words", "promise", "dates"]);
  const consent = start("consent", ["asking", "consenting"], [{ block: "ending", who: ["asking", "consenting"], notice_days: 0 }]);
  assert.deepEqual(consent.sections.map((s) => s.kind), ["words", "ending"]);
  assert.deepEqual((consent.sections[1] as any).who, ["consenting"]);
  assert.deepEqual(start("blank", ["first_party", "second_party"]).sections, []);
});

test("the line under a typed person says who it names", async () => {
  const { foundLine, personLine, usernameOf, lookupKey } = await import("./people");
  const key = "uhCAk" + "a".repeat(48);
  const ana = { did: `did:flowsta:${key}`, username: "ana", display_name: "Ana Ruiz", profile_picture: null, has_vault: true, known: false, is_me: false };
  assert.equal(usernameOf("@Ana"), "ana");
  assert.equal(usernameOf(key), null, "an identity is never taken for a username");
  assert.equal(lookupKey(key), `did:flowsta:${key}`);
  assert.equal(foundLine("ana", { ana }), "Found: Ana Ruiz (@ana).");
  assert.equal(foundLine("ana", {}), "Looking for @ana...");
  assert.match(foundLine("zed", { zed: "nobody" }), /^Nobody has the username @zed/);
  assert.equal(foundLine(key, {}), "", "a whole identity needs no line here");
  assert.match(foundLine("uhCAkabc", {}), /not whole yet/);
  assert.equal(personLine("ana", { ana: { ...ana, is_me: true } }, "That is you."), "That is you.");
  assert.equal(personLine(key, { [`did:flowsta:${key}`]: ana }, "x"), "Found: Ana Ruiz (@ana).");
  assert.match(personLine(key, { [`did:flowsta:${key}`]: "nobody" }, "x"), /No name is known/);
  assert.equal(personLine("ana@example.com", {}, "x", true), "", "an email is not looked up");
});

test("a reference to another clause is written by its name and reads as its number", async () => {
  const { referTo, referTargets, referenceNotes, clauseName, isReferredTo } = await import("./builder");
  const doc = {
    format: "flowsta.agreement.v1",
    title: "x",
    blocks: [
      { block: "parties", roles: { a: [ME] } },
      { block: "clause", heading: "Payment", text: "The fee is 4,000." },
      { block: "ending", who: ["a"], notice_days: 14 },
      { block: "clause", heading: "Late payment", text: "Interest runs." },
    ],
  };
  const draft = fromDocument(doc);
  // Nothing refers to anything: no clause carries a name.
  assert.deepEqual(toDocument(draft, doc).blocks, doc.blocks);
  assert.deepEqual(referTargets(draft, 2).map((t) => t.label), ["1. Payment", "2. Ending it"]);

  // "payment" is a kind of block, so the name steps aside.
  referTo(draft, 2, 0, null);
  referTo(draft, 2, 1, 0);
  const late = draft.sections[2];
  assert.equal(late.kind === "words" && late.text, "[[ending]] Interest runs. [[payment_2]]");
  assert.deepEqual(referenceNotes(draft, 2), [
    { written: "[[ending]]", reads: "clause 2 (Ending it)" },
    { written: "[[payment_2]]", reads: "clause 1 (Payment)" },
  ]);
  const blocks = toDocument(draft, doc).blocks as { name?: string }[];
  assert.deepEqual(blocks.map((b) => b.name), [undefined, "payment_2", undefined, undefined]);

  // Moved, the reference reads as the new number, and what is written does not change.
  draft.sections.unshift(draft.sections.pop()!);
  assert.deepEqual(referenceNotes(draft, 0).map((n) => n.reads), ["clause 3 (Ending it)", "clause 2 (Payment)"]);
  // A part of a clause, typed by hand, keeps its tail.
  const first = draft.sections[0];
  if (first.kind === "words") first.text = "See [[payment_2.2(b)(i)]] and [[gone]].";
  assert.deepEqual(referenceNotes(draft, 0), [
    { written: "[[payment_2.2(b)(i)]]", reads: "clause 2.2(b)(i) (Payment)" },
    { written: "[[gone]]", reads: null },
  ]);
  // No longer referred to: the name is not written.
  if (first.kind === "words") first.text = "Nothing.";
  assert.equal(isReferredTo(draft, "payment_2"), false);
  assert.ok((toDocument(draft, doc).blocks as { name?: string }[]).every((b) => b.name === undefined));
  // A name read from a document is kept.
  const named = fromDocument({ ...doc, blocks: [doc.blocks[0], { block: "clause", name: "fee", text: "x" }, { block: "clause", text: "See [[fee]]." }] });
  assert.equal((toDocument(named, doc).blocks as { name?: string }[])[1].name, "fee");
  assert.equal(clauseName("The Fee!", ["the_fee"]), "the_fee_2");
  assert.equal(clauseName("", []), "clause_2");
  // A kind of block is never a clause's name: a table is one now.
  assert.equal(clauseName("Table", []), "table_2");
});

test("a file is attached by its fingerprint, once, and calls for which wins beside a rule", async () => {
  const { attach } = await import("./builder");
  const doc = {
    format: "flowsta.agreement.v1",
    title: "x",
    blocks: [
      { block: "parties", roles: { a: [ME] } },
      { block: "ending", who: ["a"], notice_days: 14 },
    ],
  };
  const draft = fromDocument(doc);
  assert.deepEqual(draft.attachments, []);
  assert.equal(needsWins(draft), false);
  const plan = { name: "plan.png", sha256: "a".repeat(64), perceptual: "0f".repeat(8) };
  assert.equal(attach(draft, plan), null);
  assert.match(attach(draft, { ...plan, name: "other.png" }) ?? "", /already attached/);
  assert.match(attach(draft, { name: "plan.png", sha256: "b".repeat(64) }) ?? "", /Rename one/);
  assert.equal(attach(draft, { name: "terms.pdf", sha256: "b".repeat(64) }), null);
  // An attached file is the author's words: beside a rule, the agreement says which wins.
  assert.equal(needsWins(draft), true);
  const out = toDocument(draft, doc);
  assert.deepEqual(out.attachments, [plan, { name: "terms.pdf", sha256: "b".repeat(64) }]);
  assert.equal(out.if_words_and_rules_disagree, "rules");
  // Read back as it was written; with the last one removed, nothing about files is left.
  assert.deepEqual(fromDocument(out).attachments, draft.attachments);
  draft.attachments.length = 0;
  const bare = toDocument(draft, { ...out, if_document_and_attachment_disagree: "attachment" });
  assert.equal("attachments" in bare || "if_document_and_attachment_disagree" in bare, false);
});

test("a table, defined terms, typed clause numbers and an AI with no end date", async () => {
  const { defineTerm, lostTerms, undefinedTerms, typedClauses, termsIn, tableRows, nameAt, refNumbers } = await import("./builder");
  const draft = fromDocument({ blocks: [{ block: "parties", roles: { a: [ME], b: [DANA] } }] });
  draft.sections = [
    { kind: "words", heading: "Payment", text: 'In this agreement:\n- "Fee" means the 4,000.\n- "Work" means the logo.\n\nSee clause 2 and clause 9.' },
    { kind: "table", heading: "Rates", header: true, rows: [["Role", "Day Rate", ""], [" Designer ", "600 | net", ""], ["", "", ""]] },
  ];
  assert.deepEqual(tableRows(draft.sections[1].kind === "table" ? draft.sections[1].rows : []), [["Role", "Day Rate"], ["Designer", "600 net"]]);
  assert.deepEqual(typedClauses(draft, 0), ["9"]);
  assert.deepEqual(undefinedTerms(draft), [{ at: 0, term: "Fee" }, { at: 0, term: "Work" }]);
  assert.equal(defineTerm(draft, 0, ' "Fee" '), null);
  assert.equal(defineTerm(draft, 0, "fee"), '"fee" is defined already.');
  assert.match(defineTerm(draft, 0, "10") ?? "", /plain words/);
  assert.match(defineTerm(draft, 0, "Deposit") ?? "", /do not hold/);
  assert.equal(defineTerm(draft, 0, ""), "Select the words to define first.");
  assert.equal(defineTerm(draft, 1, "Day Rate"), null);
  assert.deepEqual(termsIn(draft, 0), ["Fee"]);
  assert.deepEqual(undefinedTerms(draft), [{ at: 0, term: "Work" }]);
  assert.equal(nameAt(draft, 1), "rates");
  assert.deepEqual(refNumbers(draft), { payment_2: 1, rates: 2 });
  const doc = toDocument(draft, {});
  // The clause's name is written because a term is defined in it; the term points at the item that sets it.
  assert.deepEqual(doc.terms, [{ term: "Fee", defined_in: "payment_2.1(a)" }, { term: "Day Rate", defined_in: "rates" }]);
  assert.deepEqual((doc.blocks as { block: string; name?: string }[]).map((b) => [b.block, b.name]), [["parties", undefined], ["clause", "payment_2"], ["table", "rates"]]);
  const back = fromDocument(doc);
  assert.deepEqual(back.terms, [{ term: "Fee", in: "payment_2", part: ".1(a)" }, { term: "Day Rate", in: "rates", part: "" }]);
  assert.deepEqual(toDocument(back, doc), doc);
  // The words change and no longer hold the term: it is said, and the term is not written.
  if (draft.sections[0].kind === "words") draft.sections[0].text = "Nothing of it here.";
  assert.deepEqual(lostTerms(draft), ["Fee"]);
  // A block removed takes its terms out of the document.
  draft.sections.pop();
  assert.deepEqual(lostTerms(draft), ["Fee", "Day Rate"]);
  assert.deepEqual((toDocument(draft, {}).terms as { term: string }[]).map((t) => t.term), ["Fee"]);

  // A table whose first row was left empty has no heading row: the next row is not made one.
  const loose = fromDocument({ blocks: [{ block: "parties", roles: { a: [ME], b: [DANA] } }] });
  loose.sections = [{ kind: "table", heading: "", header: true, rows: [["", ""], ["Design", "500"], ["Build", "900"]] }];
  assert.equal("header" in (toDocument(loose, {}).blocks as object[])[1], false);

  const ai = fromDocument({ blocks: [{ block: "parties", roles: { a: [ME] } }] });
  ai.sections = [{ kind: "ais", named: [{ name: "Scribe", ai: "", answersTo: ME, may: "Draft notes.", until: { date: "", moment: null } }] }];
  assert.match(emptyOnes(ai).join(" "), /always named until a date/);
});

test("a block's number is the one the agreement will give it", async () => {
  const { blockNumbers, numberAt, refNumbers, referTargets, referenceNotes, typedClauses, nameAt } = await import("./builder");
  const draft = fromDocument({ blocks: [{ block: "parties", roles: { a: [ME], b: [DANA] } }] });
  draft.sections = [
    { kind: "dates", from: { date: "", moment: null }, until: { date: "", moment: null } } as never,
    { kind: "words", heading: "Payment", text: "Paid on delivery." },
    { kind: "words", heading: "", text: "" },
    { kind: "words", heading: "Late", text: "As set out in clause 2 and clause 3." },
  ];
  // The empty dates and the empty words are left out of what is sent, so they take no number.
  assert.deepEqual(blockNumbers(draft), [null, 1, null, 2]);
  assert.deepEqual(numberAt(draft, 2), { has: null, takes: 2 });
  assert.equal(nameAt(draft, 1), "payment_2");
  if (draft.sections[3].kind === "words") draft.sections[3].text += " See [[payment_2]].";
  assert.deepEqual(refNumbers(draft), { payment_2: 1 });
  assert.deepEqual(referTargets(draft, 3).map((t) => t.label), ["Dates", "1. Payment", "Words"]);
  assert.equal(referenceNotes(draft, 3)[0].reads, "clause 1 (Payment)");
  assert.deepEqual(typedClauses(draft, 3), ["3"]);
  const sent = toDocument(draft, {}).blocks as { block: string }[];
  assert.deepEqual(sent.map((b) => b.block), ["parties", "clause", "clause"]);
});

test("a block that is removed takes its terms, and its name is not handed on while something points at it", async () => {
  const { defineTerm, removeSection, nameAt } = await import("./builder");
  const draft = fromDocument({ blocks: [{ block: "parties", roles: { a: [ME], b: [DANA] } }] });
  draft.sections = [
    { kind: "words", heading: "Fee", text: "The Fee is 4,000." },
    { kind: "words", heading: "Late", text: "Interest runs." },
  ];
  assert.equal(defineTerm(draft, 0, "Fee"), null);
  assert.equal(nameAt(draft, 0), "fee");
  if (draft.sections[1].kind === "words") draft.sections[1].text = "Interest runs, see [[fee]].";
  removeSection(draft, 0);
  assert.deepEqual(draft.terms, []);
  // The term can be defined again, and a new block headed the same is not what the old reference means.
  draft.sections.push({ kind: "words", heading: "Fee", text: "Another Fee." });
  assert.equal(nameAt(draft, 1), "fee_2");
  assert.equal(defineTerm(draft, 1, "Fee"), null);
});

test("a term keeps the line its author picked while that line holds it", async () => {
  const { defineTerm } = await import("./builder");
  const draft = fromDocument({ blocks: [{ block: "parties", roles: { a: [ME], b: [DANA] } }] });
  draft.sections = [{ kind: "words", heading: "Fee", text: "The Fee is due on signing.\n\nOther words.\n\nFee means the amount in the table." }];
  assert.equal(defineTerm(draft, 0, "Fee", 2), null);
  assert.deepEqual(toDocument(draft, {}).terms, [{ term: "Fee", defined_in: "fee.3" }]);
  // The picked line stops holding it: the first line that does is where it is defined.
  if (draft.sections[0].kind === "words") draft.sections[0].text = "The Fee is due on signing.\n\nOther words.\n\nIt means the amount.";
  assert.deepEqual(toDocument(draft, {}).terms, [{ term: "Fee", defined_in: "fee.1" }]);
});

test("who a person signs for is written with them and read back", () => {
  const draft = fromDocument({ blocks: [{ block: "parties", roles: { client: [{ person: ME, for: "Acme Pty Ltd", as: "Director" }], maker: [DANA] } }] });
  assert.deepEqual(draft.people[0], { role: "client", kind: "person", who: ME, wrapped: true, signsFor: "Acme Pty Ltd", signsAs: "Director" });
  const same = toDocument(draft, {}).blocks as { roles: Record<string, unknown[]> }[];
  assert.deepEqual(same[0].roles, { client: [{ person: ME, for: "Acme Pty Ltd", as: "Director" }], maker: [DANA] });
  // Typed with loose spaces and no capacity: one line, and no "as".
  draft.people[1] = { role: "maker", kind: "person", who: DANA, signsFor: "  Dana   Design  Ltd ", signsAs: " " };
  // Cleared: the person stands for themselves again.
  draft.people[0] = { role: "client", kind: "person", who: ME, signsFor: "", signsAs: "Director" };
  const now = toDocument(draft, {}).blocks as { roles: Record<string, unknown[]> }[];
  assert.deepEqual(now[0].roles, { client: [ME], maker: [{ person: DANA, for: "Dana Design Ltd" }] });
});

test("the list of definitions: rows become a clause and its terms, and open again as rows", async () => {
  const { addDefinition, definitionProblem, definitionRows, definitionsAt, kindName, newSection, syncDefinitions } = await import("./builder");
  const draft = fromDocument({});
  draft.people = [
    { role: "first_party", kind: "person", who: "did:flowsta:uhCAkaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" },
    { role: "second_party", kind: "person", who: "did:flowsta:uhCAkbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb" },
  ];
  draft.sections = [newSection("definitions", draft), { kind: "words", heading: "Payment", text: 'The Fee is due. See the "Services".' }];
  assert.equal(definitionsAt(draft), 0);
  assert.equal(kindName(draft.sections[0]), "Definitions");
  const list = draft.sections[0];
  assert.ok(list.kind === "words" && list.rows);
  // Nothing is written, and nothing is wrong, while a row is empty.
  syncDefinitions(draft, 0);
  assert.equal(list.text, "");
  assert.equal(definitionProblem(draft, 0, 0), null);
  // Next waits on a block with a row that cannot be written, and on nothing else.
  const { unfinishedDefinitions } = await import("./builder");
  assert.equal(unfinishedDefinitions(draft), null);
  list.rows[0] = { term: "Fee", means: "" };
  assert.equal(unfinishedDefinitions(draft), 0);
  list.rows[0] = { term: "Fee", means: "  the amount   paid, 4,000 " };
  assert.equal(unfinishedDefinitions(draft), null);
  list.rows.push({ term: "fee", means: "again" }, { term: "Bad*term", means: "x" }, { term: "Half", means: "" }, { term: "", means: "no word" });
  syncDefinitions(draft, 0);
  assert.equal(list.text, '"Fee" means the amount paid, 4,000');
  assert.deepEqual(draft.terms, [{ term: "Fee", in: "definitions", part: "" }]);
  assert.equal(definitionProblem(draft, 0, 0), null);
  assert.match(definitionProblem(draft, 0, 1) ?? "", /in this list already/);
  assert.match(definitionProblem(draft, 0, 2) ?? "", /plain words/);
  assert.match(definitionProblem(draft, 0, 3) ?? "", /Say what "Half" means/);
  assert.match(definitionProblem(draft, 0, 4) ?? "", /Name the word/);
  // "Define it" on words set in quotes: into the list, its meaning still to type; not twice.
  assert.equal(addDefinition(draft, '"Services"'), 0);
  assert.equal(addDefinition(draft, "services"), 0);
  assert.equal(list.rows.filter((row) => row.term === "Services").length, 1);
  list.rows.find((row) => row.term === "Services")!.means = "the design work";
  syncDefinitions(draft, 0);
  assert.equal(list.text, '"Fee" means the amount paid, 4,000\n\n"Services" means the design work');
  assert.deepEqual(draft.terms.map((t) => `${t.term}@${t.in}${t.part ?? ""}`), ["Fee@definitions.1", "Services@definitions.2"]);
  // Written into the document as a clause with its terms, and opened again as rows.
  const document = toDocument(draft, {}) as { blocks: { block: string; heading?: string; name?: string; text?: string }[]; terms: { term: string; defined_in: string }[] };
  const clause = document.blocks.find((block) => block.heading === "Definitions");
  assert.equal(clause?.name, "definitions");
  assert.deepEqual(document.terms, [{ term: "Fee", defined_in: "definitions.1" }, { term: "Services", defined_in: "definitions.2" }]);
  const again = fromDocument(document);
  const opened = again.sections[definitionsAt(again)];
  assert.ok(opened.kind === "words");
  assert.deepEqual(opened.rows, [{ term: "Fee", means: "the amount paid, 4,000" }, { term: "Services", means: "the design work" }]);
  // A clause headed "Definitions" that holds other words stays words.
  assert.equal(definitionRows('"Fee" means x\n\nAnd something else.'), null);
  assert.equal(definitionRows(""), null);
  // With no list yet, "Define it" makes one, first.
  const bare = fromDocument({});
  bare.sections = [{ kind: "words", heading: "", text: "x" }];
  assert.equal(addDefinition(bare, "Term"), 0);
  assert.equal(bare.sections.length, 2);
});
