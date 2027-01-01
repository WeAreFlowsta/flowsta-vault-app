import assert from "node:assert/strict";
import { test } from "node:test";
import {
  addedBlock, answer, blockTitle, count, daysWords, decisionsLeft, hasGap, howMany, isWhole, liftedBlock, lookedAt, moreIsSaid, neededOf, newRoleBlock, pageChanges, pageOf, palette, readyLeft, reads, restRows, reviewParts, roleLines,
  saysIn, sentBlocks, shownSays, startAtOnce, stays, stillMissing, thingOf, unchanged, wholeNumber, whoSigns, withoutRole, wordChanges, type Placed,
} from "./team-page";
import { SAMPLE_PAGE, SAMPLE_TEMPLATES, sampleAnswer } from "./team-page-sample";

const club = () => pageOf(SAMPLE_PAGE);
const at = (page: ReturnType<typeof club>, part: string): Placed => page.blocks.find((block) => block.part === part)!;

test("only what a block says is sent, never what the page keeps for itself", () => {
  const page = club();
  reads(at(page, "objection"), "objection:days", "Days: a whole number");
  for (const block of sentBlocks(page.blocks)) assert.ok(!("key" in block) && !("says" in block) && !("bad" in block));
  // An answer that follows another rule is null, and is sent as that.
  assert.equal(sentBlocks(page.blocks).find((block) => block.part === "keeping")!.answers!["keeping.removed"], null);
});

test("what the Vault read lands at the blocks it was asked about, whatever was moved since", () => {
  const page = club();
  const keys = page.blocks.map((block) => block.key);
  const asked = sentBlocks(page.blocks);
  page.blocks = [...page.blocks.slice(1), page.blocks[0]];
  const looked = sampleAnswer("team_page_look", { team: null, blocks: asked }) as Parameters<typeof lookedAt>[1];
  looked.missing.push({ at: 4, says: "Say who decides this." }, { at: null, says: "Too long." });
  lookedAt(page, looked, keys);
  assert.deepEqual(page.missing, [{ key: keys[4], says: "Say who decides this." }, { key: null, says: "Too long." }]);
  assert.equal(at(page, "add_member").key, keys[4]);
  assert.deepEqual(page.mine.map((key) => page.blocks.find((block) => block.key === key)!.part), ["role.committee"]);
  // A block taken out takes what it was missing with it.
  page.blocks = page.blocks.filter((block) => block.key !== keys[4]);
  assert.deepEqual(stillMissing(page), [{ key: null, says: "Too long." }]);
});

test("a page is whole only when the Vault has read it and every field reads", () => {
  const page = club();
  assert.ok(isWhole(page));
  const objection = at(page, "objection");
  reads(objection, "objection:days", "Days it is shown: a whole number, 1 to 90");
  assert.ok(!isWhole(page));
  // Another answer takes the fields of the one before with it.
  answer(objection, "objection", "said");
  assert.ok(isWhole(page));
  page.settled = false;
  assert.ok(!isWhole(page));
});

test("another answer or count does not keep the day of the one before", () => {
  const block: Placed = { key: 1, part: "add_member", says: [], steps: [{ needed: 1, of: ["committee"] }], answers: { "ends.needed.add_member": { until: "2027-06-30" } } };
  count(block, [{ needed: 2, of: ["committee"] }]);
  assert.deepEqual(block.answers, {});
  const look: Placed = { key: 2, part: "objection", says: [], answers: { objection: "said", "ends.objection": { until: "2027-06-30" } } };
  answer(look, "objection", { notice_days: 2, holds_days: 7 });
  assert.deepEqual(look.answers, { objection: { notice_days: 2, holds_days: 7 } });
});

test("a role taken out leaves its decisions asking whom", () => {
  const page = club();
  page.blocks = page.blocks.filter((block) => block.part !== "role.committee");
  withoutRole(page.blocks, "committee");
  assert.deepEqual(at(page, "add_member").steps, [{ needed: 1, of: [] }]);
  assert.deepEqual(at(page, "change_agreement").steps, [{ needed: "more_than_half", of: [] }]);
});

test("blocks are named by what they are, a role by its name on the page", () => {
  const page = club();
  const title = (part: string) => blockTitle(at(page, part), page.blocks, page.is_a);
  assert.deepEqual([title("words"), title("role.committee"), title("add_member"), title("change_agreement")], ["Purpose", "Committee", "Letting someone in", "Changing these rules"]);
  at(page, "role.committee").name = "Garden crew";
  assert.equal(title("role.committee"), "Garden crew");
  assert.equal(blockTitle({ part: "end_team" }, page.blocks, "a club"), "Ending the club");
  assert.equal(blockTitle({ part: "sign" }, page.blocks, null), "Signing for the team");
  assert.deepEqual([thingOf("a cooperative"), thingOf("an organization"), thingOf("partners"), thingOf(null)], ["cooperative", "organization", "team", "team"]);
  assert.deepEqual(saysIn(page.blocks, "committee", page.is_a), ["letting someone in", "choosing who holds a role", "changing these rules"]);
});

test("a role says how many and for how long", () => {
  assert.deepEqual(roleLines({ part: "role.board", at_least: 3, at_most: 9, term: { days: 730 } }), ["There are 3 to 9.", "Each is chosen for 2 years at a time."]);
  assert.deepEqual(roleLines({ part: "role.chair", at_least: 1, at_most: 1 }), ["There is always 1."]);
  assert.deepEqual(roleLines({ part: "role.member" }), []);
  assert.deepEqual([daysWords(365), daysWords(1095), daysWords(90), daysWords(1)], ["a year", "3 years", "90 days", "a day"]);
});

test("what is as usual is left out of a block only where it says nothing anyone asked for", () => {
  const block = { part: "remove_member", steps: [], answers: { removal_notice: "none" as const }, says: [{ id: "needed.remove_member", says: "It takes one." }, { id: "removal_notice", says: "No notice." }] };
  assert.deepEqual(shownSays(block), ["It takes one."]);
  assert.deepEqual(shownSays({ ...block, answers: { removal_notice: 7 } }), ["It takes one.", "No notice."]);
  // An answer this page does not know is always shown.
  assert.deepEqual(shownSays({ ...block, answers: {}, says: [{ id: "something", says: "Said." }] }), ["Said."]);
});

test("the card adds what is not there, and each new block has a place in the page", () => {
  const page = club();
  assert.ok(!palette(page.blocks).some((one) => one.what === "join" || one.what === "objection"));
  assert.deepEqual(decisionsLeft(page.blocks), ["remove_member", "sign", "end_team"]);
  const decision = addedBlock("decision", page)!;
  assert.deepEqual([decision.part, decision.steps], ["remove_member", [{ needed: "more_than_half", of: ["committee"] }]]);
  assert.equal(addedBlock("join", page), null);
  assert.equal(liftedBlock("keeping", page), null);
  assert.equal(liftedBlock("pause_ais", page)!.part, "pause_ais");
  const first = newRoleBlock(page.blocks);
  assert.notEqual(newRoleBlock([...page.blocks, first]).part, first.part);
  // Changing what was added changes nothing of what it came from.
  decision.steps![0].of.push("member");
  assert.deepEqual(at(page, "change_agreement").steps, [{ needed: "more_than_half", of: ["committee"] }]);
});

test("the two rules every team needs, a role someone holds and the last role stay", () => {
  const page = club();
  const stay = (part: string, held: string[] = []) => stays(at(page, part), page.blocks, held);
  assert.deepEqual([stay("add_member"), stay("change_agreement"), stay("join"), stay("role.member"), stay("role.member", ["member"])], [true, true, false, false, true]);
  page.blocks = page.blocks.filter((block) => block.part !== "role.member");
  assert.ok(stay("role.committee"));
});

test("started at one press, words with a place to fill in wait", () => {
  const from = SAMPLE_TEMPLATES.find((one) => one.id === "club")!;
  assert.ok(hasGap(from.blocks[0]));
  assert.equal(startAtOnce(from.blocks).length, from.blocks.length - 1);
  assert.ok(!hasGap({ part: "role.a", about: "[x]" }));
  assert.deepEqual(readyLeft(from.ready, from.blocks).map((one) => [one.what, one.heading]), [["ready:1", "Dues"]]);
});

test("the usual answers stand in one order, and the rest on asking", () => {
  const { first, more } = restRows(club().rest);
  assert.deepEqual(first.map((one) => one.part), ["remove_member", "sign", "end_team", "cannot_act", "pause_ais"]);
  assert.deepEqual(more.map((one) => one.part), ["remind_days"]);
});

test("changes are counted block by block, and typing a name as it was is none", () => {
  const base = club();
  const page = club();
  at(page, "role.member").name = "Member ";
  at(page, "role.committee").about = " Looks after the club. ";
  assert.deepEqual(pageChanges(base, page), []);
  at(page, "add_member").steps = [{ needed: 2, of: ["committee"] }];
  page.blocks = page.blocks.filter((block) => block.part !== "objection");
  page.blocks.push({ part: "words", heading: "Dues", text: "Ten a year.", says: [], key: page.next++ });
  page.title = "Hill Garden";
  assert.deepEqual(pageChanges(base, page).map((one) => [one.title, one.what]), [["The name", "Changed"], ["Letting someone in", "Changed"], ["Dues", "New"], ["Time to object", "Taken out"]]);
  const other = club();
  other.blocks = [...other.blocks.slice(1), other.blocks[0]];
  assert.deepEqual(pageChanges(base, other).map((one) => one.title), ["The order"]);
});

test("what is signed is shown from what the Vault found, all of it", () => {
  const base = club();
  const page = club();
  page.blocks = page.blocks.filter((block) => block.part !== "objection");
  const rules = [
    { part: "add_member", before: "It takes one.", now: "It takes two." },
    { part: "objection", before: "Shown for 2 days.", now: null },
    { part: "sign", before: null, now: "The committee signs." },
    { part: null, before: null, now: "Something of the whole." },
  ];
  const changed = {
    now: [], before: [], takes_over: null, unreadable: false,
    words: [{ before: null, now: { heading: "Removing someone", text: "Never." }, after: { part: "join", heading: null } }, { before: { heading: "Purpose", text: "Old." }, now: null, after: null }],
    about: [{ role: "member", before: null, now: "Takes part" }],
    moved: [{ what: { part: "join", heading: null }, after: null }],
  };
  const parts = reviewParts(base, page, rules, changed);
  assert.deepEqual(parts.map((part) => [part.title, part.what, part.words]), [
    ["Letting someone in", "Changed", false],
    ["Time to object", "Taken out", false],
    ["Signing for the team", "New", false],
    ["The team as a whole", "Changed", false],
    ["Member", "Changed", false],
    ["Removing someone", "New", true],
    ["Purpose", "Taken out", true],
    ["Joining", "Moved", false],
  ]);
  // Nothing of it is lost on the way.
  const shown = JSON.stringify(parts);
  for (const text of ["It takes one.", "It takes two.", "Shown for 2 days.", "The committee signs.", "Something of the whole.", "Never.", "Old.", "Takes part", "After Joining.", "Now first."]) assert.ok(shown.includes(text), text);
  // Taken out: time to object. Differs: letting in, and the member's line.
  assert.equal(unchanged(base, page, parts), base.blocks.length - 3);
  assert.match(whoSigns(base), /more than half of the role Committee/);
});

test("one text against another keeps every letter of both", () => {
  const [before, now] = ["It takes any one of the role Manager.", "It takes any two of the role Manager and Staff."];
  const all = wordChanges(before, now);
  assert.equal(all.filter((one) => one.change !== "added").map((one) => one.text).join(""), before);
  assert.equal(all.filter((one) => one.change !== "removed").map((one) => one.text).join(""), now);
  assert.deepEqual(wordChanges("", "New words"), [{ text: "New words", change: "added" }]);
  const long = "a ".repeat(3000);
  assert.deepEqual(wordChanges(long, `${long}b`).map((one) => one.change), ["removed", "added"]);
});

test("numbers and how many are read as they are typed", () => {
  assert.deepEqual([wholeNumber("", 1, 9), wholeNumber(" 3 ", 1, 9), wholeNumber("10", 1, 9), wholeNumber("3.5", 1, 9), wholeNumber("x", 1, 9)], [null, 3, undefined, undefined, undefined]);
  assert.equal(howMany(5)[0][1], "Any 5 of");
  assert.equal(howMany("all").length, 6);
  assert.deepEqual([neededOf("2"), neededOf("all")], [2, "all"]);
});

test("more is open from the start only where it is not as usual", () => {
  const page = club();
  assert.ok(!moreIsSaid(at(page, "keeping")) && !moreIsSaid(at(page, "change_agreement")));
  // The Vault gives the fields of an answer in an order of its own.
  assert.ok(!moreIsSaid({ part: "cannot_act", answers: { cannot_act: { the_others: true, after_days: 30 }, nobody_left: { after_days: 30, the_rest: "three_quarters" } } }));
  assert.ok(moreIsSaid({ part: "cannot_act", answers: { cannot_act: "nobody_yet" } }));
  assert.ok(moreIsSaid({ part: "change_agreement", answers: { "needed.tighten": 1 } }));
  assert.ok(moreIsSaid({ part: "keeping", answers: { leave_notice: { days: 7, roles: ["manager"] } } }));
});
