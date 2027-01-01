import assert from "node:assert/strict";
import { test } from "node:test";
import { asSent, blockTitle, byKey, pageChanges, pageOf, reviewParts, sentBlocks, shownSays, stepsLast, stepTitle, withNewRole, withoutRole, type Block, type BlockOut, type Looked, type PageStore } from "./team-page";
import { applied, asBefore, canPutBack, closeInside, confirmersOf, eventTyped, heirsOf, insideAsked, insideOf, isEveryone, landsAt, lookedInside, marksAt, MAX_LATER, newStep, pageAt, putBack, setEvent, setKind, spotOn, stepChanges, stepInShort, stepKind } from "./team-steps";

const out = (blocks: Block[]): BlockOut[] => blocks.map((block) => ({ ...block, says: [{ id: block.part, says: `Says ${block.part}.` }] }));
const director = { needed: 1, of: ["director"] };
const page = (...more: Block[]): PageStore =>
  pageOf({
    title: "Harbor Tools",
    is_a: "a company",
    blocks: out([{ part: "words", heading: "Purpose", text: "We make tools." }, { part: "role.director" }, { part: "role.staff" }, { part: "add_member", steps: [director] }, { part: "change_agreement", steps: [director] }, { part: "app.polls", powers: [{ power: "app:polls:vote", says: "Vote", of: ["staff"] }] }, ...more]),
    rest: out([{ part: "sign", steps: [director] }, { part: "keeping", answers: { "keeping.added": "team_keeps" } }]),
  });
const add = (now: PageStore, kind: string) => {
  const made = newStep(kind, now.blocks)!;
  now.blocks = stepsLast([...now.blocks, { ...made, key: now.next++ }]);
  return now.blocks.find((block) => block.part === made.part)!;
};
const at = (now: PageStore, part: string) => now.blocks.find((block) => block.part === part)!;
/** Changes a decision on the page of a step, and goes back to the page it is on. */
const change = (now: PageStore, step: string, part: string, of: string[]) => {
  now.inside = insideOf(now, step);
  at(now.inside.page, part).steps = [{ needed: 1, of }];
  return closeInside(now);
};

test("a step waits for one thing, and what is typed for it is what is signed", () => {
  const now = page();
  const step = add(now, "revenue");
  assert.deepEqual([step.part, step.step!.event, step.step!.by, step.step!.needed], ["later.step_1", "", ["director"], "more_than_half"]);
  assert.equal(blockTitle(step, now.blocks, null), "What changes later");
  setEvent(step, " $1,000,000 ");
  assert.equal(step.step!.event, "yearly revenue passes $1,000,000");
  assert.equal(stepTitle(step.step!), "When \u201cyearly revenue passes $1,000,000\u201d");
  assert.deepEqual([stepKind({ step: step.step }), eventTyped(step)], ["revenue", "$1,000,000"]);
  setEvent(step, "");
  assert.equal(step.step!.event, "");
  setKind(step, "customers", now.blocks);
  setEvent(step, "1,000");
  assert.deepEqual([step.step!.event, eventTyped({ step: step.step })], ["there are 1,000 customers", "1,000"]);
  setKind(step, "people", now.blocks);
  assert.deepEqual([step.step!.people, "event" in step.step!, stepTitle(step.step!)], [0, false, "What changes later"]);
  step.step!.people = 50;
  assert.equal(stepTitle(step.step!), "When the team has 50 people");
  setKind(step, "date", now.blocks);
  assert.deepEqual([step.step!.day, "people" in step.step!], ["", false]);
  step.step!.day = "2028-07-01";
  assert.match(stepTitle(step.step!), /^On .*2028/);
  setKind(step, "own", now.blocks);
  setEvent(step, "we open a second shop");
  assert.deepEqual([stepKind({ step: step.step }), eventTyped(step)], ["own", "we open a second shop"]);
  // Who confirms is sent only where someone does.
  assert.deepEqual(Object.keys(sentBlocks([{ part: "later.a", step: { day: "2028-07-01", by: ["director"], needed: 1 } }])[0].step!), ["day"]);
});

test("steps stand after everything else, and there are so many at most", () => {
  const now = page();
  for (let n = 0; n < MAX_LATER; n++) add(now, "own");
  assert.equal(newStep("own", now.blocks), null);
  const words = { ...out([{ part: "words", text: "More." }])[0], key: 900 };
  assert.deepEqual(stepsLast([...now.blocks, words]).findIndex((block) => block.key === 900), 6);
});

test("a step holds only the blocks that are another from then on", () => {
  const now = page();
  const step = add(now, "own");
  assert.deepEqual(stepChanges(insideOf(now, step.part)), []);
  const key = change(now, step.part, "add_member", ["staff"]);
  assert.equal(key, step.key);
  assert.deepEqual(step.step!.blocks, [{ part: "add_member", steps: [{ needed: 1, of: ["staff"] }] }]);
  assert.deepEqual(stepChanges(insideOf(now, step.part)).map((one) => [one.title, one.what]), [["Letting someone in", "Changed"]]);
  // The page as it is now is not touched, and what the step leaves alone follows it.
  assert.deepEqual(at(now, "add_member").steps, [director]);
  at(now, "change_agreement").steps = [{ needed: "all", of: ["director"] }];
  assert.deepEqual(at(insideOf(now, step.part).page, "change_agreement").steps, [{ needed: "all", of: ["director"] }]);
  // Changed back, it is none of the step's changes any more.
  change(now, step.part, "add_member", ["director"]);
  assert.deepEqual(step.step!.blocks, []);
});

test("opened and left as it was, a step stays as it was", () => {
  const now = page({ part: "later.a", step: { event: "we open a shop", by: ["director"], needed: 1, blocks: [{ part: "sign", steps: [{ needed: 1, of: ["staff", "director"] }] }], words: [{ heading: null, text: "Thanks." }] } });
  const before = JSON.stringify(at(now, "later.a").step);
  now.inside = insideOf(now, "later.a");
  closeInside(now);
  assert.equal(JSON.stringify(at(now, "later.a").step), before);
  assert.equal(now.inside, null);
});

test("a usual answer, an app and words in a step", () => {
  const now = page();
  const step = add(now, "own");
  now.inside = insideOf(now, step.part);
  const inside = now.inside;
  inside.page.blocks.push({ ...structuredClone(inside.page.rest[1]), answers: { "keeping.added": "team_keeps_and_copy" }, key: inside.page.next++ }, { part: "words", heading: " ", text: "We share the profit.", says: [], key: inside.page.next++ });
  inside.page.blocks = inside.page.blocks.filter((block) => block.part !== "app.polls");
  assert.deepEqual(stepChanges(inside).map((one) => one.what), ["New", "New", "Taken out"]);
  closeInside(now);
  assert.deepEqual([step.step!.blocks!.map((block) => block.part), step.step!.gone, step.step!.words], [["keeping"], ["app.polls"], [{ heading: null, text: "We share the profit." }]]);
  // All of it is there when it is opened again, and the team's own words are not.
  const again = insideOf(now, step.part).page;
  assert.deepEqual(again.blocks.filter((block) => ["words", "keeping", "app.polls"].includes(block.part)).map((block) => block.text ?? block.part), ["keeping", "We share the profit."]);
});

test("a later step is written on the one before it", () => {
  const now = page();
  const [one, two] = [add(now, "own"), add(now, "own")];
  change(now, one.part, "change_agreement", ["director", "staff"]);
  assert.deepEqual(at(insideOf(now, two.part).page, "change_agreement").steps![0].of, ["director", "staff"]);
  assert.deepEqual(stepChanges(insideOf(now, two.part)), []);
  // Who gets the rules is who did not have them before, and the step waits for five of them.
  assert.deepEqual([heirsOf(now, one), heirsOf(now, two), one.step!.first], [["staff"], [], { role: "staff", at_least: 5 }]);
  // Whose word brings a step: who changes the rules now and at every step before it.
  change(now, one.part, "change_agreement", ["staff"]);
  assert.deepEqual([confirmersOf(now, one.part), confirmersOf(now, two.part)], [["director"], []]);
  assert.deepEqual([isEveryone(["director", "staff"], now.blocks), isEveryone(["director"], now.blocks), isEveryone([], now.blocks)], [true, false, false]);
});

test("a block there is put back as it is just before the step", () => {
  const now = page();
  const step = add(now, "own");
  const inside = (now.inside = insideOf(now, step.part));
  const block = at(inside.page, "add_member");
  assert.equal(canPutBack(inside, block), false);
  block.steps = [{ needed: 1, of: ["staff"] }];
  assert.equal(canPutBack(inside, block), true);
  putBack(inside, block.key);
  assert.deepEqual(stepChanges(inside), []);
  asBefore(inside);
  assert.equal(inside.page.settled, true);
});

test("the Vault is asked for the steps up to this one, and its answer is put at its blocks", () => {
  const now = page();
  const [one] = [add(now, "own"), add(now, "own")];
  const inside = (now.inside = insideOf(now, one.part));
  at(inside.page, "add_member").steps = [{ needed: 1, of: ["staff"] }];
  const asked = insideAsked(now, one.part, inside).blocks;
  assert.deepEqual([asked.length, asked.at(-1)!.step!.event, asked.at(-1)!.step!.by], [now.blocks.length - 1, "it happens", ["director", "staff"]]);
  const none = asked.map(() => null);
  const looked: Looked = { says: asked.map(() => []), short: none, rest: [], mine: [], missing: [], then: [...none.slice(1), { blocks: inside.page.blocks.map((block) => ({ ...block, says: [{ id: block.part, says: "Then." }] })), rest: [] }] };
  lookedInside(now, inside, looked, asked);
  assert.equal(at(inside.page, "add_member").says[0].says, "Then.");
  // What is wrong there stands at its block; what is wrong elsewhere is said to be.
  const wrong = (missing: Looked["missing"]) => {
    lookedInside(now, inside, { says: [], short: [], rest: [], mine: [], missing }, asked);
    return inside.page.missing.map((one) => [inside.page.blocks.find((block) => block.key === one.key)?.part ?? null, one.says]);
  };
  assert.deepEqual(wrong([{ at: asked.length - 1, within: "add_member", says: "Say who." }]), [["add_member", "Say who."]]);
  assert.deepEqual(wrong([{ at: asked.length - 1, says: "No rule holds until a day." }]), [[null, "No rule holds until a day."]]);
  assert.deepEqual(wrong([{ at: 1, says: "Say what it is called." }])[0][0], null);
  assert.match(wrong([{ at: 1, says: "Say what it is called." }])[0][1]!, /as it is now/);
});

test("a role that is new or gone is so in the steps too", () => {
  const now = page();
  const step = add(now, "own");
  step.step!.by = ["director", "staff"];
  change(now, step.part, "add_member", ["staff"]);
  withNewRole(now.blocks, "new_1");
  now.blocks.splice(3, 0, { part: "role.new_1", name: "Worker", says: [], key: now.next++ });
  assert.deepEqual(step.step!.by, ["director", "staff", "new_1"]);
  now.blocks = now.blocks.filter((block) => block.part !== "role.staff");
  withoutRole(now.blocks, "staff");
  assert.deepEqual([step.step!.by, step.step!.blocks![0].steps![0].of], [["director", "new_1"], []]);
});

test("the Vault's own names of roles are the page's again", () => {
  const blocks: Block[] = [{ part: "role.new_1", name: "Night watch" }, { part: "role.staff", name: "Crew" }, { part: "role.director" }];
  const given: Block[] = [{ part: "role.night_watch" }, { part: "sign", steps: [{ needed: 1, of: ["crew", "director"] }] }, { part: "app.polls", powers: [{ power: "app:polls:vote", says: "crew", of: ["night_watch"] }] }, { part: "another_look", answers: { another_look: { from: "crew", one_in: 10 }, other: { roles: ["crew"] } } }];
  const named = byKey(given, blocks);
  assert.deepEqual([named.map((block) => block.part), named[2].powers![0].of], [["role.new_1", "sign", "app.polls", "another_look"], ["new_1"]]);
  assert.deepEqual([named[1].steps![0].of, named[2].powers![0].says, named[3].answers], [["staff", "director"], "crew", { another_look: { from: "staff", one_in: 10 }, other: { roles: ["staff"] } }]);
});

test("a step that came is made on the page, and those after it stay", () => {
  const now = page();
  const [one, two] = [add(now, "own"), add(now, "own")];
  change(now, one.part, "add_member", ["staff"]);
  one.step!.words = [{ heading: "Profit", text: "We share it." }];
  one.step!.gone = ["app.polls"];
  const base = structuredClone(now);
  applied(now, one.part);
  assert.deepEqual(now.blocks.map((block) => block.part), ["words", "role.director", "role.staff", "add_member", "change_agreement", "words", two.part]);
  assert.deepEqual(at(now, "add_member").steps, [{ needed: 1, of: ["staff"] }]);
  assert.deepEqual(pageChanges(base, now).map((change) => change.what), ["Changed", "New", "Taken out", "Taken out"]);
});

test("the page from a step on, with what is another then", () => {
  const now = page();
  const step = add(now, "own");
  change(now, step.part, "add_member", ["staff"]);
  step.step!.words = [{ heading: null, text: "Thanks." }];
  assert.deepEqual([marksAt(now, 0), marksAt(now, 1)], [{}, { add_member: "Changed" }]);
  assert.equal(pageAt(now, 0).blocks.some((block) => block.step), false);
  const then = pageAt(now, 1).blocks;
  assert.deepEqual(then.filter((block) => block.part === "words").map((block) => [block.text, block.key < 0]), [["We make tools.", false], ["Thanks.", true]]);
});

test("a step that puts a block back at the usual answer still has it", () => {
  const now = page();
  const step = add(now, "own");
  change(now, step.part, "change_agreement", ["staff"]);
  // The Vault gives a block that is back at the usual answer among the rest.
  step.step!.blocks = [{ part: "add_member", steps: [director] }];
  const all = out([{ part: "role.director" }, { part: "role.staff" }, { part: "change_agreement", steps: [director] }]);
  step.then = { blocks: all, rest: out([{ part: "add_member", steps: [director] }, { part: "sign", steps: [director] }]) };
  const inside = insideOf(now, step.part);
  assert.equal(inside.page.blocks.filter((block) => block.part === "add_member").length, 1);
  assert.deepEqual(inside.page.rest.map((block) => block.part), ["sign"]);
});

test("the page from a later step on has the words of the steps before it, and a role's own sentences there", () => {
  const now = page();
  const [one, two] = [add(now, "own"), add(now, "own")];
  change(now, one.part, "add_member", ["staff"]);
  one.step!.words = [{ heading: "First", text: "One." }];
  change(now, two.part, "change_agreement", ["staff"]);
  two.step!.words = [{ heading: "Second", text: "Two." }];
  const words = pageAt(now, 2).blocks.filter((block) => block.part === "words");
  assert.deepEqual(words.map((block) => [block.text, block.key < 0]), [["We make tools.", false], ["One.", false], ["Two.", true]]);
  two.then = { blocks: [{ part: "role.staff", name: "Old", says: [{ id: "role.staff", says: "Staff change the rules." }] }], rest: [] };
  at(now, "role.staff").name = "Crew";
  const role = at(pageAt(now, 2), "role.staff");
  assert.deepEqual([role.name, role.says[0].says], ["Crew", "Staff change the rules."]);
});

test("the diagram of a later step leads to what the step brings, and to the page for the rest", () => {
  const now = page();
  const [one, two] = [add(now, "own"), add(now, "own")];
  change(now, one.part, "add_member", ["staff"]);
  one.step!.words = [{ heading: "First", text: "One." }];
  change(now, two.part, "change_agreement", ["staff"]);
  two.step!.words = [{ heading: "Second", text: "Two." }];
  const from = (part: string, at = 2) => spotOn(now, at, { key: 99, part });
  assert.deepEqual([from("add_member").part, from("change_agreement").part, from("change_agreement", 1).part], [one.part, two.part, "change_agreement"]);
  assert.deepEqual([from("role.staff").key, from("sign")], [at(now, "role.staff").key, { key: null, part: "sign" }]);
  const words = pageAt(now, 2).blocks.filter((block) => block.part === "words").map(({ key, part }) => spotOn(now, 2, { key, part }).part);
  assert.deepEqual(words, ["words", one.part, two.part]);
});

test("a dragged block lands above what changes later, and a later change under the rest", () => {
  const now = page();
  const rest = now.blocks.length;
  assert.deepEqual([landsAt(now.blocks, null, false), landsAt(now.blocks, 2, false), landsAt(now.blocks, 2, true)], [null, 2, rest]);
  add(now, "own");
  assert.deepEqual([landsAt(now.blocks, null, false), landsAt(now.blocks, rest, false), landsAt(now.blocks, null, true), landsAt(now.blocks, 0, true), landsAt(now.blocks, -1, true)], [rest, rest, null, rest, -1]);
});

test("a new role confirms what anyone in the team does, and not what those who change the rules do", () => {
  const now = page();
  const step = add(now, "own");
  step.step!.by = ["director", "staff"];
  withNewRole(now.blocks, "guest");
  assert.deepEqual(step.step!.by, ["director", "staff", "guest"]);
  at(now, "change_agreement").steps = [{ needed: 1, of: ["director", "staff"] }];
  step.step!.by = ["director", "staff"];
  withNewRole(now.blocks, "guest");
  assert.deepEqual(step.step!.by, ["director", "staff"]);
});

test("once it is said that a step does not wait for anyone, that stays", () => {
  const now = page();
  const step = add(now, "own");
  change(now, step.part, "change_agreement", ["staff"]);
  assert.deepEqual(step.step!.first, { role: "staff", at_least: 5 });
  step.step = { ...step.step, first: null };
  change(now, step.part, "add_member", ["staff"]);
  assert.equal(step.step!.first ?? null, null);
});

test("whoever signs a change reads which step it is in", () => {
  const comes = "Once the team has 50 people, these rules change.";
  const parts = reviewParts(null, null, [{ part: "later.a", before: "From then on: two.", now: "From then on: all.", comes }], { now: [], before: [], takes_over: null, unreadable: false, words: [{ before: null, now: { heading: "Profit", text: "We share it.", step: "a" }, after: null, comes }] });
  assert.deepEqual(parts.map((part) => part.note), [`Part of a change that comes later. ${comes}`, `Not part of the agreement yet. ${comes}`]);
  const own = reviewParts(null, null, [{ part: "later.a", before: null, now: comes, comes }], null);
  assert.equal(own[0].note, null);
});

test("a step in short: who confirms it, each thing it changes, and what it waits for", () => {
  const now = page();
  const step = add(now, "own");
  assert.deepEqual([stepInShort(now, step).parts, stepInShort(now, step).who], [[], "More than half of those with the role director confirm that it happened."]);
  change(now, step.part, "add_member", ["staff"]);
  step.step = { ...step.step, needed: 1, asks: true, first: { role: "staff", at_least: 5 }, words: [{ heading: null, text: "Thanks." }] };
  // Half filled, it says what is picked so far.
  const half = stepInShort(now, step, false);
  assert.deepEqual([half.who, half.comes], ["Any one person with the role director confirms that it happened.", "Then these changes are put to those who decide:"]);
  assert.deepEqual(half.parts, [{ title: "Letting someone in", lines: ["Takes any one person with the role staff."] }]);
  assert.deepEqual([half.words.length, half.waits], [1, ["It waits until at least 5 people hold the role Staff."]]);
  step.step = { ...step.step, by: ["director", "staff"] };
  assert.equal(stepInShort(now, step).who, "Anyone in the team can confirm that it happened.");
  const two = add(now, "date");
  assert.deepEqual([stepInShort(now, two).who, stepInShort(now, step).waits.length], [null, 1]);
  assert.match(stepInShort(now, two).waits[0], /^These changes come in this order\./);
});

test("a step in short also says what changes because of it, which nobody picked there", () => {
  const now = page();
  const step = add(now, "own");
  change(now, step.part, "change_agreement", ["director", "staff"]);
  const either = { needed: 1, of: ["director", "staff"] };
  const takes = (part: string, of: string, steps = [director]): BlockOut => ({ part, steps, says: [{ id: `needed.${part}`, says: `Takes ${of}.` }], short: `Takes ${of}.` });
  const [alone, both] = ["any one director", "a director or staff"];
  for (const one of [...now.blocks, ...now.rest]) if (one.steps) Object.assign(one, takes(one.part, alone));
  step.then = { blocks: [...out([{ part: "role.director" }, { part: "role.staff" }]), takes("add_member", alone), takes("change_agreement", both, [either])], rest: [takes("sign", both, [either]), ...out([{ part: "keeping", answers: { "keeping.added": "team_keeps" } }])] };
  const said = stepInShort(now, step);
  assert.deepEqual(said.parts.map((one) => one.title), ["Changing these rules"]);
  assert.deepEqual(said.follow, [{ title: "Signing for the company", lines: ["Takes a director or staff."] }]);
  // What it no longer asks is said, and what a page else goes without.
  Object.assign(at(now, "change_agreement"), { says: [{ id: "needed.change_agreement", says: "Takes any one director." }, { id: "everyone_signs", says: "Every person signs." }] });
  step.step!.blocks!.push({ part: "remove_member", answers: { removal_notice: "none" } });
  const removes = (notice: string) => ({ ...takes("remove_member", alone), answers: { removal_notice: notice === "Nobody is told." ? "none" : { days: 7 } } as BlockOut["answers"], says: [{ id: "needed.remove_member", says: `Takes ${alone}.` }, { id: "removal_notice", says: notice }] });
  now.blocks.push({ ...removes("It is shown for 7 days."), key: now.next++ });
  step.then.blocks.push(removes("Nobody is told."));
  assert.deepEqual(stepInShort(now, step).parts.map((one) => one.lines), [["Takes a director or staff.", "No longer: Every person signs."], [`Takes ${alone}.`, "Nobody is told."]]);
  // Not known while the Vault has not read it.
  step.then = null;
  assert.deepEqual(stepInShort(now, step).follow, []);
});

test("a step says when it comes and what changes, and each is reviewed under its own heading", () => {
  const block: BlockOut = { part: "later.a", step: { people: 50 }, says: [{ id: "later.a", says: "Once the team has 50 people, these rules change." }, { id: "later.a.waits", says: "It waits." }, { id: "later.a.needed.sign", says: "From then on: anyone signs." }] };
  assert.equal(shownSays(block, [block], true).length, 3);
  assert.deepEqual(shownSays({ ...block, says: [] }, [block]), ["Shown once everything is filled in."]);
  const [was, is] = [page(), page(block)];
  const words = [{ before: null, now: { heading: "Profit", text: "We share it.", step: "a" }, after: null }];
  const parts = reviewParts(was, is, [{ part: "later.a", before: null, now: "Once the team has 50 people, these rules change." }], { now: [], before: [], takes_over: null, unreadable: false, words });
  assert.deepEqual(parts.map((part) => [part.title, part.what]), [["When the team has 50 people", "New"], ["Profit", "New"]]);
  assert.match(parts[1].note!, /^Not part of the agreement yet/);
  assert.deepEqual(reviewParts(null, null, [{ part: "later.a", before: null, now: "Once." }], null).map((part) => [part.title, part.what]), [["What changes later", "New"]]);
  assert.equal(asSent(is.blocks.at(-1)!), JSON.stringify({ part: "later.a", step: { people: 50 } }));
});

test("everything on the page from a step on has a key of its own", () => {
  const now = page();
  const [one, two] = [add(now, "own"), add(now, "own")];
  one.step!.words = [{ heading: null, text: "First." }, { heading: null, text: "Second." }];
  two.step!.words = [{ heading: null, text: "Third." }];
  for (const at of [0, 1, 2]) {
    const keys = pageAt(now, at).blocks.map((block) => block.key);
    assert.equal(new Set(keys).size, keys.length, `${at}: ${keys}`);
  }
  // And the words of an earlier step still lead to it.
  const second = pageAt(now, 2).blocks.find((block) => block.text === "Second.")!;
  assert.equal(spotOn(now, 2, { key: second.key, part: "words" }).part, one.part);
});

test("a block set back to the usual answer in a step says what it says, and once", () => {
  const now = page({ part: "team_ends", answers: { team_ends: "none" } });
  const step = add(now, "own");
  const inside = (now.inside = insideOf(now, step.part));
  const asked = insideAsked(now, step.part, inside).blocks;
  const none = asked.map(() => null);
  const usual: BlockOut = { part: "add_member", steps: [director], says: [{ id: "add_member", says: "As usual." }] };
  lookedInside(now, inside, { says: asked.map(() => []), short: none, rest: [], mine: [], missing: [], then: [...none.slice(1), { blocks: inside.page.blocks.filter((block) => block.part !== "add_member"), rest: [usual, ...inside.page.rest] }] }, asked);
  assert.equal(at(inside.page, "add_member").says[0].says, "As usual.");
  assert.deepEqual(inside.page.rest.map((block) => block.part), ["sign", "keeping"]);
});

test("a step goes on waiting for someone while anyone new gets the rules", () => {
  const now = page({ part: "role.worker" });
  const step = add(now, "own");
  change(now, step.part, "change_agreement", ["staff", "worker"]);
  assert.equal(step.step!.first!.role, "staff");
  change(now, step.part, "change_agreement", ["worker"]);
  assert.deepEqual(step.step!.first, { role: "worker", at_least: 5 });
  // Said that it waits for nobody: that stays.
  step.step!.first = null;
  change(now, step.part, "add_member", ["staff"]);
  assert.equal(step.step!.first, null);
  change(now, step.part, "change_agreement", ["director"]);
  assert.equal(step.step!.first, null);
});
