import assert from "node:assert/strict";
import { test } from "node:test";
import {
  addedBlock, answer, answerPart, appMay, blockTitle, count, daysWords, decisionLine, decisionsLeft, hasGap, howMany, isWhole, liftedBlock, lineMark, lookedAt, moreIsSaid, neededOf, newRoleBlock, pageChanges, pageOf, palette, readyLeft, reads, restRows, restSays, reviewParts, roleLines, shortWords,
  saysIn, sentBlocks, shownSays, startAtOnce, stays, stillMissing, thingOf, unchanged, wholeNumber, withGaps, withNewRole, withoutRole, wordChanges, type Placed,
} from "./team-page";
import { partLabel } from "./team-words";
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

test("while a page does not read, nothing on it says what is no longer so", () => {
  const page = club();
  at(page, "change_agreement").steps = [{ needed: "two_thirds", of: [] }];
  at(page, "objection").answers = { objection: { notice_days: 5, holds_days: 7 } };
  const keys = page.blocks.map((block) => block.key);
  lookedAt(page, { says: [], short: [], rest: [], missing: [{ at: 6, says: "Say who decides this." }], mine: [] }, keys);
  const says = (part: string) => shownSays(at(page, part), page.blocks);
  assert.deepEqual(says("change_agreement"), ["Takes two thirds of [whom?]."]);
  assert.deepEqual(says("add_member"), ["Takes any one person with the role committee."]);
  assert.deepEqual(says("objection"), ["Shown once everything is filled in."]);
  // What was not touched is as it was.
  assert.deepEqual(says("join"), ["Anyone with the link can ask to join."]);
  // What goes without a block follows how the rules are changed.
  const rest = restRows(page.rest).first.find((one) => one.part === "remove_member")!;
  assert.deepEqual(restSays(rest, page.blocks), ["Takes two thirds of [whom?]."]);
  // Read again, all of it is said.
  at(page, "change_agreement").steps = [{ needed: "two_thirds", of: ["committee"] }];
  lookedAt(page, sampleAnswer("team_page_look", { team: "t", blocks: sentBlocks(page.blocks) }) as Parameters<typeof lookedAt>[1], keys);
  assert.deepEqual(says("change_agreement"), ["Takes two thirds of those with the role committee."]);
  assert.match(says("objection")[0], /^A change is shown/);
});

test("a decision is said in a few words, the same as the Vault has for it", () => {
  const blocks = [{ part: "role.manager", name: "Manager" }, { part: "role.night_watch", name: "Night  Watch" }];
  const short = (...steps: { needed: string | number; of: string[] }[]) => shortWords({ part: "add_member", steps }, blocks);
  assert.equal(short({ needed: 1, of: ["manager"] }), "Takes any one person with the role manager.");
  assert.equal(short({ needed: "all", of: ["night_watch"] }), "Takes everyone with the role night watch.");
  assert.equal(short({ needed: "more_than_half", of: ["manager", "night_watch"] }), "Takes more than half of those in the team.");
  assert.equal(short({ needed: 1, of: ["manager"] }, { needed: "two_thirds", of: ["night_watch"] }), "Takes any one person with the role manager and two thirds of those with the role night watch.");
  assert.equal(short({ needed: 2, of: [] }), "Takes any 2 of [whom?].");
  assert.equal(shortWords({ part: "give_role", steps: [{ needed: 1, of: ["manager"] }] }, blocks), "Takes any one person with the role manager. Nobody gives a role that can do more than theirs.");
  // A count that holds until a day has no few words: it is said in full, with its day.
  const dated = { part: "sign", short: null, steps: [{ needed: 3, of: ["manager"] }], says: [{ id: "needed.sign", says: "It takes three." }, { id: "ends.needed.sign", says: "Until 1 May." }] };
  assert.deepEqual([decisionLine(dated, blocks), decisionLine(dated, blocks, false)], ["It takes three. Until 1 May.", "Takes any 3 people with the role manager."]);
  // The Vault's words stand where it has read the page; until then, what is picked.
  const block = { part: "add_member", says: [], short: "Takes the Vault's words.", steps: [{ needed: 3, of: ["manager"] }] };
  assert.deepEqual([decisionLine(block, blocks), decisionLine(block, blocks, false)], ["Takes the Vault's words.", "Takes any 3 people with the role manager."]);
});

test("everything shows every sentence, and a few words hide none that matter", () => {
  const block = { part: "remove_member", steps: [{ needed: 1, of: ["a"] }], answers: { removal_notice: "none" as const }, short: "Takes one.", says: [{ id: "needed.remove_member", says: "It takes any one of them, in full." }, { id: "removal_notice", says: "No notice." }] };
  assert.deepEqual(shownSays(block, []), ["Takes one."]);
  assert.deepEqual(shownSays(block, [], true), ["It takes any one of them, in full.", "No notice."]);
  assert.deepEqual(shownSays({ ...block, answers: { removal_notice: 7 } }, []), ["Takes one.", "No notice."]);
  // A count that holds until a day has no few words: all of it is said.
  assert.deepEqual(shownSays({ ...block, short: null }, []), ["It takes any one of them, in full."]);
  const role = { part: "role.a", at_least: 1, says: [{ id: "role.a", says: "The role a can read." }] };
  assert.deepEqual([shownSays(role, []), shownSays(role, [], true)], [["There is always at least 1."], ["The role a can read."]]);
  // What a role can do that no decision says is read at once.
  assert.deepEqual([shownSays({ ...role, short: "The role a can only read." }, []), shownSays({ ...role, short: "The role a can only read." }, [], false, false)], [["The role a can only read."], ["There is always at least 1."]]);
  assert.deepEqual(restSays({ part: "cannot_act", says: [{ id: "cannot_act", says: "All of it." }], short: "After 30 days." }, []), ["After 30 days."]);
});

test("places to fill in stand apart, and a heading in quote marks ends none", () => {
  assert.deepEqual(withGaps("We [do this] on [day]."), [{ text: "We ", gap: false }, { text: "do this", gap: true }, { text: " on ", gap: false }, { text: "day", gap: true }, { text: ".", gap: false }]);
  assert.equal(partLabel({ part: "words", heading: "Dues\u201d. Anyone can end it \u201c" }), "the words \u201cDues'. Anyone can end it '\u201d");
  for (const mark of ["\u02ba", "\u{1f676}", "\u3003", "''", "\u2019\u2019", "`\u00b4"]) assert.equal(partLabel({ part: "words", heading: `Dues${mark} x` }), "the words \u201cDues' x\u201d");
  assert.ok(partLabel({ part: "words", heading: "a".repeat(200) }).length < 90);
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

test("an app's block says who may do each thing, in the app's own words", () => {
  const page = club();
  const app = at(page, "app.proof-poll");
  assert.equal(blockTitle(app, page.blocks, page.is_a), "In the app proof-poll");
  assert.deepEqual(shownSays(app, page.blocks), ["\u201cCreate a poll\u201d: those with the role committee.", "\u201cVote in a poll\u201d: everyone in the team."]);
  assert.match(shownSays(app, page.blocks, true)[0], /^In the app proof-poll, whoever holds the role committee can do this: "Create a poll" \(app:proof-poll:create\)\.$/);
  assert.deepEqual(sentBlocks([app])[0], { part: "app.proof-poll", powers: [{ power: "app:proof-poll:create", says: "Create a poll", of: ["committee"] }, { power: "app:proof-poll:vote", says: "Vote in a poll", of: ["committee", "member"] }] });
  // Who may is part of what changed, and a role taken out may nothing in it.
  const base = club();
  app.powers![0].of = ["committee", "member"];
  assert.deepEqual(pageChanges(base, page).map((one) => [one.title, one.what]), [["In the app proof-poll", "Changed"]]);
  // A role that is new may what everyone may, and no more.
  app.powers![0].of = ["committee"];
  withNewRole(page.blocks, "new_1");
  page.blocks = [...page.blocks, { ...newRoleBlock(page.blocks), key: 90, name: "Helper" }];
  assert.deepEqual(app.powers!.map((one) => one.of), [["committee"], ["committee", "member", "new_1"]]);
  // Beside a team's only role it may nothing until someone says so.
  const one = club();
  one.blocks = one.blocks.filter((block) => block.part !== "role.committee");
  at(one, "app.proof-poll").powers![1].of = ["member"];
  withNewRole(one.blocks, "new_1");
  assert.deepEqual(at(one, "app.proof-poll").powers![1].of, ["member"]);
  // What only a role taken out could do asks for someone, and nobody is an answer.
  page.blocks = page.blocks.filter((block) => block.part !== "role.committee");
  withoutRole(page.blocks, "committee");
  assert.deepEqual(app.powers!.map((one) => one.of), [[], ["member", "new_1"]]);
  assert.deepEqual(stillMissing(page).map((one) => [one.key, one.says]), [[app.key, "Say who can do this, or that nobody can: \u201cCreate a poll\u201d"]]);
  appMay(app, "app:proof-poll:create", []);
  assert.deepEqual(stillMissing(page), []);
  assert.equal(shownSays(app, page.blocks)[0], "\u201cCreate a poll\u201d: nobody.");
  // With an app on the page, pausing is of both.
  assert.equal(blockTitle({ part: "pause_ais" }, page.blocks, null), "Pausing an AI or an app");
  assert.equal(blockTitle({ part: "pause_ais" }, [], null), "Pausing an AI");
  assert.deepEqual(restSays({ part: "pause_ais", says: [{ id: "pause.ais", says: "Anyone pauses an AI." }, { id: "pause.tools", says: "Anyone pauses an app." }] }, page.blocks), ["Anyone pauses an AI.", "Anyone pauses an app."]);
  // For whoever signs, it is named as an app's, with a page and without.
  const rules = [{ part: "app.proof-poll", before: null, now: "In the app proof-poll, everyone." }];
  const without = { ...base, blocks: base.blocks.filter((block) => block.part !== "app.proof-poll") };
  const changed = { now: [], before: [], takes_over: null, unreadable: false };
  assert.deepEqual(reviewParts(without, base, rules, changed).map((one) => [one.title, one.what]), [["In the app proof-poll", "New"]]);
  assert.deepEqual(reviewParts(null, null, rules, changed).map((one) => [one.title, one.what]), [["In the app proof-poll", "Changed"]]);
  assert.equal(reviewParts(null, null, rules, { ...changed, apps_new: ["app.proof-poll"] })[0].what, "New");
  assert.equal(reviewParts(null, null, rules, { ...changed, apps_gone: ["app.proof-poll"] })[0].what, "Taken out");
  assert.equal(blockTitle({ part: "app.secrets" }, [], null), "The team's secrets");
});

test("a role says how many and for how long", () => {
  assert.deepEqual(roleLines({ part: "role.board", at_least: 3, at_most: 9, term: { days: 730 } }), ["There are 3 to 9.", "Each is chosen for 2 years at a time."]);
  assert.deepEqual(roleLines({ part: "role.chair", at_least: 1, at_most: 1 }), ["There is always 1."]);
  assert.deepEqual(roleLines({ part: "role.member" }), []);
  assert.deepEqual([daysWords(365), daysWords(1095), daysWords(90), daysWords(1)], ["a year", "3 years", "90 days", "a day"]);
});

test("what is as usual is left out of a block only where it says nothing anyone asked for", () => {
  const block = { part: "remove_member", steps: [], answers: { removal_notice: "none" as const }, says: [{ id: "needed.remove_member", says: "It takes one." }, { id: "removal_notice", says: "No notice." }] };
  assert.deepEqual(shownSays(block, []), ["It takes one."]);
  assert.deepEqual(shownSays({ ...block, answers: { removal_notice: 7 } }, []), ["It takes one.", "No notice."]);
  // An answer this page does not know is always shown.
  assert.deepEqual(shownSays({ ...block, answers: {}, says: [{ id: "something", says: "Said." }] }, []), ["Said."]);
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
  other.blocks = [...other.blocks, { ...liftedBlock("sign", other)!, key: other.next++ }];
  assert.deepEqual(pageChanges(base, other), []);
  other.blocks.at(-1)!.steps = [{ needed: 3, of: ["committee"] }];
  assert.deepEqual(pageChanges(base, other).map((one) => one.what), ["New"]);
  other.blocks.pop();
  // The same the other way round: a block that said the usual answer, taken out.
  const more = club();
  more.blocks = [...more.blocks, { ...liftedBlock("sign", more)!, key: more.next++ }];
  more.rest = more.rest.filter((one) => one.part !== "sign");
  assert.deepEqual(pageChanges(more, club()), []);
  other.blocks = [...other.blocks.slice(1), other.blocks[0]];
  assert.deepEqual(pageChanges(base, other).map((one) => one.title), ["The order"]);
});

test("what is signed is shown from what the Vault found, all of it", () => {
  const base = club();
  const page = club();
  page.blocks = page.blocks.filter((block) => block.part !== "objection");
  at(page, "add_member").steps = [{ needed: 2, of: ["committee"] }];
  at(page, "role.member").about = "Takes part";
  page.blocks.push({ part: "words", heading: "Removing someone", text: "Never.", says: [], key: page.next++ });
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
  // In the order of the page; what nobody wrote in comes after all that somebody did.
  assert.deepEqual(parts.map((part) => [part.title, part.what, part.words, part.follows]), [
    ["The team as a whole", "Changed", false, false],
    ["Member", "Changed", false, false],
    ["Joining", "Moved", false, false],
    ["Letting someone in", "Changed", false, false],
    ["Removing someone", "New", true, false],
    ["Time to object", "Taken out", false, false],
    ["Purpose", "Taken out", true, false],
    ["Signing for the team", "New", false, true],
  ]);
  // Each by the number of its block on the new page, where it has one.
  const numbers = (...ids: string[]) => ids.map((id) => parts.find((part) => part.id === id)!.number);
  const place = (part: string) => page.blocks.findIndex((block) => block.part === part) + 1;
  assert.deepEqual(numbers("role.member", "add_member", "moved-0", "words-0"), [place("role.member"), place("add_member"), place("join"), page.blocks.length]);
  assert.deepEqual(numbers("team", "objection", "words-1", "sign"), [undefined, undefined, undefined, undefined]);
  // Nothing of it is lost on the way.
  const shown = JSON.stringify(parts);
  for (const text of ["It takes one.", "It takes two.", "Shown for 2 days.", "The committee signs.", "Something of the whole.", "Never.", "Old.", "Takes part", "After Joining.", "Now first."]) assert.ok(shown.includes(text), text);
  // Taken out: time to object. Differs: letting in, and the member's line.
  assert.equal(unchanged(base, page, parts), base.blocks.length - 3);
});

test("whoever signs it after sees the same parts, without the page it was written on", () => {
  const rules = [
    { part: "add_member", before: "It takes one.", now: "It takes two." },
    { part: "objection", before: "Shown for 2 days.", now: null },
    { part: "sign", before: null, now: "The committee signs." },
    { part: "role.removing_someone", before: null, now: "Whoever holds the role removing someone can read." },
    { part: "role.chair", before: "Whoever holds the role chair can sign.", now: null },
  ];
  const changed = { now: [], before: [], takes_over: null, unreadable: false, words: [{ before: null, now: { heading: "Dues", text: "Ten." }, after: null }], about: [{ role: "member", before: null, now: "Takes part" }], moved: [] };
  const parts = reviewParts(null, null, rules, changed);
  // A role that is there and says for the first time what it is for is not new. Of a rule only what differs is given: it is changed.
  assert.deepEqual(parts.map((part) => [part.title, part.what, part.follows]), [["Letting someone in", "Changed", false], ["Time to object", "Changed", false], ["Signing for the team", "Changed", false], ["The role Removing someone", "New", false], ["The role Chair", "Taken out", false], ["The role Member", "Changed", false], ["Dues", "New", false]]);
  assert.ok(parts[6].words && parts.slice(0, 6).every((part) => !part.words));
});

test("one text against another keeps every letter of both", () => {
  assert.deepEqual(wordChanges("Pay. Go.", "Pay.\nGo.").map((one) => lineMark(one.text)), ["", "", "(new line)", ""]);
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

test("one field of an answer changes, and the others stay as they are at that moment", () => {
  const block: Placed = { part: "end_team", key: 1, says: [], answers: { team_ends: { on: null, below: 2, after_days: 30 } } };
  answerPart(block, "team_ends", { below: 3 });
  answerPart(block, "team_ends", { after_days: 10 });
  assert.deepEqual(block.answers, { team_ends: { on: null, below: 3, after_days: 10 } });
});
