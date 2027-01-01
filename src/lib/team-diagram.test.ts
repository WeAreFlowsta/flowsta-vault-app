import assert from "node:assert/strict";
import { test } from "node:test";
import { diagramOf, wire } from "./team-diagram";
import { pageOf, type BlockOut } from "./team-page";

const role = (key: string, more: Partial<BlockOut> = {}): BlockOut => ({ part: `role.${key}`, says: [], ...more });
const takes = (part: string, ...steps: [string | number, ...string[]][]): BlockOut => ({ part, says: [], steps: steps.map(([needed, ...of]) => ({ needed, of })) });
const page = (blocks: BlockOut[], rest: BlockOut[] = []) => pageOf({ title: "Acme", is_a: "a club", blocks, rest });

test("each role is a box under whoever chooses it, or lets it in", () => {
  const club = page(
    [
      { part: "words", heading: "Purpose", text: "We garden.", says: [] },
      role("member", { about: "Takes part" }),
      role("treasurer", { term: { days: 365 } }),
      role("committee"),
      takes("add_member", [1, "treasurer"]),
      takes("give_role", ["more_than_half", "committee"]),
      takes("sign", [1, "committee", "treasurer"]),
      takes("change_agreement", ["two_thirds", "committee"], [1, "treasurer"]),
      { part: "join", says: [] },
    ],
    [takes("end_team", ["all", "committee"]), { part: "cannot_act", says: [] }],
  );
  const { rows, everyone } = diagramOf(club);
  assert.deepEqual(rows.map((row) => row.map((box) => [box.role, box.up])), [[["committee", []]], [["treasurer", ["committee"]]], [["member", ["treasurer"]]]]);
  const [committee, treasurer, member] = rows.flat();
  assert.equal(treasurer.how, "Chosen by more than half of those with the role committee, for a year at a time.");
  assert.equal(member.how, "Let in by any one person with the role treasurer.");
  assert.deepEqual([member.decides, member.about], [[], "Takes part"]);
  assert.deepEqual(committee.decides.map((one) => [one.title, one.line, one.key === null]), [
    ["Choosing who holds a role", "More than half of them", false],
    ["Signing for the club", "Any one of them and Treasurer, counted together", false],
    // What holds without a block is said too, and leads to its row.
    ["Ending the club", "All of them", true],
    ["Changing these rules", "Two thirds of them, with any one person with the role treasurer", false],
  ]);
  // What is left holds for everyone, and words people wrote are never said as a rule.
  assert.deepEqual(everyone.map((one) => [one.title, one.words]), [["Purpose", true], ["Joining", false]]);
});

test("people who choose one another stand side by side, and nothing is made up where nobody is picked", () => {
  const { rows } = diagramOf(page([role("a"), role("b"), takes("add_member", [1, "a"]), takes("give_role", [1, "a"], [1, "b"]), takes("change_agreement", ["all", "a", "b"])]));
  assert.deepEqual(rows.map((row) => row.map((box) => box.role)), [["a", "b"]]);
  const unsaid = diagramOf(page([role("a"), role("b"), takes("add_member", [1]), takes("give_role"), takes("change_agreement", ["all", "a"])]));
  assert.deepEqual(unsaid.rows[0].map((box) => box.how), ["It is still to be said who chooses them.", "It is still to be said who lets them in."]);
  // A role that can do what no decision says is said in full.
  assert.equal(diagramOf(page([role("a", { short: "Whoever holds the role a can only read." }), takes("change_agreement", [1, "a"])])).rows[0][0].says, "Whoever holds the role a can only read.");
});

test("a line goes down from one box to another, and never up", () => {
  assert.deepEqual(wire({ x: 50, bottom: 100 }, { x: 90, top: 146 }), { line: "M50 100V124H90V144", arrow: "M85 138l5 6 5-6" });
  assert.equal(wire({ x: 50, bottom: 100 }, { x: 90, top: 80 }), null);
});
