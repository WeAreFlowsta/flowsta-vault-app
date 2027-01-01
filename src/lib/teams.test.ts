import assert from "node:assert/strict";
import { test } from "node:test";
import {
  shownLine,
  rolesLine,
  heldUntilDay,
  endsSoon,
  lookLine,
  rolesEndingSoon,
  minutesWords,
  secretYesChoices,
  ruleGroups,
  ruleLabel,
  firstRules,
  saidLine,
  joinsWhen,
  joiningLine,
  emailedLine,
  askedLine,
  linkEndsLine,
  teamAccessWords,
  secretSetWords,
  keeperLine,
  keptLine,
  secretLine,
  secretName,
  secretNoLonger,
  secretUseLine,
  standingLine,
  changeWord,
  lastDay,
  noticeAnswer,
  tieAnswer,
  tieLine,
  teamEndsAnswer,
  teamEndsLine,
  leaveNoticeAnswer,
  noticeLine,
  memberUntilLine,
  heldSentences,
  heldShort,
  hoursText,
  listed,
  signedLine,
  ruleSteps,
  withStep,
  nameOf,
  pauseLine,
  teamLine,
  toolName,
  waitingForMe,
  whoText,
  startingLine,
  leavingSentences,
  endingSentences,
  pastWord,
  setupSentences,
  newStep,
  stepsOut,
  type Step,
  roleNameOf,
  IS_A_OFFERED,
  SETUP_FILLED,
  pastTeamLine,
  keptSentences,
  untilText,
  pastLine,
  pastSentence,
  roleChoices,
  inviteLater,
  withWho,
  appBy,
  appNewsLine,
  laterLine,
  pauseAskTitle,
  canAskToPause,
  type Later,
  type Past,
  type Starting,
  type Held,
  type Team,
  type Tool,
  replacingLines,
  parseDay,
  dayWords,
  TIME_WAIT,
  holdersOf,
  roleAnswer,
  roleEdit,
  newRole,
  whoAnswer,
  besideLabel,
  shortLine,
} from "./teams";

const ME = "did:flowsta:uhCAkMEMEMEMEMEMEMEMEMEMEMEMEMEMEMEMEMEMEMEMEMEMEMEME";
const SAM = "did:flowsta:uhCAkSAMSAMSAMSAMSAMSAMSAMSAMSAMSAMSAMSAMSAMSAMSAMSAM";
const DANA = "did:flowsta:uhCAkDANADANADANADANADANADANADANADANADANADANADANADA";
const known = [{ did: SAM, username: "sam" }, { did: DANA, username: null }];

const held = (over: Partial<Held>): Held => ({ role: "member", open_to_ais: false, holders: [ME, SAM], how: "do", ask: null, limits: null, ...over });
const ask = { everyone: true, yes_from: ["owner"], needed: 2, share: null, those_who_answer: "may_not" as const, waits_hours: 24, standing_yes_hours: 8, emergency: false };
const tool = (over: Partial<Tool>): Tool => ({ tool: "app:your-own-ai:gcloud", app: "your-own-ai", paused_by: null, pause: null, can_pause: [SAM], i_can_pause: false, parts: [], ...over });
const team = (over: Partial<Team>): Team => ({ me: ME, team: "ab".repeat(32), title: "Acme", members: [ME, SAM, DANA], waiting: null, in_team: true, ended: false, number: 3, changes: [], works: { tools: [], ais: [], pause_ais: { every_person: true, roles: [], people: [] } }, people: [], i_may: [], can_invite_as: [], keeping: null, roles: [], held_until: [], ai_days: 90, remind_days: 14, ends: [], look: null, can_give: [], is_a: null, history: [], later: [], pause_asks: [], timing: [], replacing: [], can_replace: [], replace_after_days: 30, replace_takes: null, ...over });

test("a person is named as you, by username, or by a short identity", () => {
  assert.equal(nameOf(ME, ME, known), "You");
  assert.equal(nameOf(SAM, ME, known), "@sam");
  assert.equal(nameOf(DANA, ME, known), "uhCAkDANA...DANADA");
  assert.equal(listed([]), "");
  assert.equal(listed(["a"]), "a");
  assert.equal(listed(["a", "b"]), "a and b");
  assert.equal(listed(["a", "b", "c"]), "a, b and c");
});

test("a tool is named by its own word, and hours as a person says them", () => {
  assert.equal(toolName("app:your-own-ai:gcloud"), "gcloud");
  assert.equal(toolName("app:notes:pin_note"), "pin note");
  assert.equal(toolName("app:notes"), "notes");
  assert.deepEqual([1, 8, 24, 36, 72].map(hoursText), ["1 hour", "8 hours", "1 day", "36 hours", "3 days"]);
});

test("how a part is held is said shortly, with the whole of it one step away", () => {
  assert.equal(heldShort(held({})), "acts on their own");
  assert.deepEqual(heldSentences(held({})), ["Whoever holds the role member does this on their own. The app records each time."]);

  const asks = held({ how: "ask", ask });
  assert.equal(heldShort(asks), "asks each time: 2 must say yes");
  assert.deepEqual(heldSentences(asks), [
    "Whoever holds the role member asks each time, a person or an AI.",
    "2 people who are each an owner must say yes. Whoever asks does not count.",
    "An ask waits 1 day for its yes, then runs out.",
    "When an AI asks, the people who answer for it cannot be the ones who say yes.",
    "A yes can be given to stand for up to 8 hours, in place of a yes each time.",
  ]);

  const aiOnly = held({ how: "ask", ask: { ...ask, everyone: false, needed: null, yes_from: ["owner", "editor"], those_who_answer: "at_most_one", standing_yes_hours: null, emergency: true } });
  assert.equal(heldShort(aiOnly), "an AI asks each time: everyone who can must say yes");
  assert.deepEqual(heldSentences(aiOnly), [
    "A person who holds the role member does this on their own. An AI with the role asks each time.",
    "Everyone who is an owner or an editor must say yes. Whoever asks does not count.",
    "An ask waits 1 day for its yes, then runs out.",
    "When an AI asks, at most one yes can come from the people who answer for it.",
    "A yes is for one request only.",
    "When the others cannot be reached, an owner alone can say yes, and it is recorded as that.",
  ]);
  assert.equal(heldSentences(held({ how: "ask", ask: { ...ask, needed: 1, those_who_answer: "may" } }))[1], "One person who is an owner must say yes. Whoever asks does not count.");
});

test("who may pause is read as the agreement states it", () => {
  assert.equal(whoText({ every_person: true, roles: [], people: [] }, ME, known), "Every person in the team");
  assert.equal(whoText({ every_person: false, roles: ["owner"], people: [SAM] }, ME, known), "whoever holds the role owner and @sam");
});

test("someone who cannot pause reads who can, by name", () => {
  assert.equal(pauseLine(tool({ i_can_pause: true, can_pause: [ME, SAM] }), ME, known), "");
  assert.equal(pauseLine(tool({}), ME, known), "@sam can pause this.");
  assert.equal(pauseLine(tool({ can_pause: [SAM, DANA] }), ME, known), "@sam and uhCAkDANA...DANADA can pause this.");
  assert.equal(pauseLine(tool({ can_pause: [] }), ME, known), "Nobody in the team can pause this right now.");
  assert.equal(pauseLine(tool({ paused_by: SAM }), ME, known), "Paused by @sam.");
  assert.equal(pauseLine(tool({ paused_by: ME, i_can_pause: true }), ME, known), "Paused by you.");
});

test("the list says what waits for the person first", () => {
  const change = { proposal: "p1", act: "remove", by: SAM, signed_by: [SAM], have: 1, needed: 2, could_sign: [ME, DANA], must_sign: [], stage: null, changed: null, stale: false, shown: null, about: null, role: null, signals: [] };
  assert.equal(teamLine(team({})), "3 members");
  assert.equal(teamLine(team({ members: [ME] })), "1 member");
  assert.equal(teamLine(team({ changes: [change] })), "1 change waits for you");
  assert.equal(waitingForMe(team({ changes: [{ ...change, signed_by: [SAM, ME] }] })).length, 0, "signed already");
  assert.equal(waitingForMe(team({ changes: [{ ...change, could_sign: [DANA] }] })).length, 0, "not mine to sign");
  assert.equal(teamLine(team({ works: { tools: [tool({ paused_by: SAM })], ais: [], pause_ais: { every_person: true, roles: [], people: [] } } })), "1 paused");
  assert.equal(teamLine(team({ waiting: "The history does not read yet." })), "Getting in step");
  assert.equal(teamLine(team({ ended: true })), "Ended");
  assert.equal(changeWord("pause_tool"), "Pause a tool");
  assert.equal(changeWord("something_new"), "A change to the team");
});

test("a team being started says who it waits for", () => {
  const starting = (over: Partial<Starting>): Starting => ({ me: ME, key: "ab".repeat(32), title: "Acme", made_by: ME, signed: [ME], waiting_for: [SAM, DANA], declined: [], state: "waiting", ...over });
  assert.equal(startingLine(starting({}), ME, known), "Waiting for @sam and uhCAkDANA...DANADA to sign.");
  assert.equal(startingLine(starting({ made_by: SAM, signed: [SAM], waiting_for: [ME, DANA] }), ME, known), "Waiting for you to sign its agreement, under Agreements.");
  assert.equal(startingLine(starting({ waiting_for: [] }), ME, known), "Everyone has signed. It starts in a moment.");
  assert.equal(startingLine(starting({ state: "declined", declined: [SAM] }), ME, known), "@sam declined. It cannot start as it is.");
  assert.equal(startingLine(starting({ state: "expired" }), ME, known), "Not everyone signed in time. It did not start.");
  assert.equal(startingLine(starting({ state: "withdrawn" }), ME, known), "It was taken back before everyone signed.");
});

test("leaving is said as the agreement states it, and promises nothing a Vault cannot do", () => {
  const usual = { added: "team_keeps_and_copy", received: "keep", when_ended: "keep", keep_days: null } as const;
  assert.deepEqual(leavingSentences(usual, "you"), [
    "What you added stays with the team. You may keep and use a copy of it.",
    "You keep what you had already received from the others.",
  ]);
  assert.deepEqual(leavingSentences(usual, "they"), [
    "What they added stays with the team. They may keep and use a copy of it.",
    "They keep what they had already received from the others.",
  ]);
  const strict = { added: "team_keeps", received: "no_rights", when_ended: "no_rights", keep_days: 90 } as const;
  assert.deepEqual(leavingSentences(strict, "you"), [
    "What you added stays with the team, and you have no rights to it any more.",
    "You have no rights any more to what you received from the others. Nothing is removed from your device by itself. The team holds your signed agreement to this.",
  ]);
  assert.equal(leavingSentences({ ...usual, added: "goes_with_them" }, "they")[0], "What they added goes with them. The team does not keep it.");
  const every = [...leavingSentences(strict, "you"), ...leavingSentences(strict, "they"), ...endingSentences(strict)].join(" ");
  assert.ok(!/guarantee|legally|binding|deleted for ever/i.test(every), every);
  assert.deepEqual(endingSentences(usual), ["If the team ends, everyone keeps what they hold of it.", "The team keeps its material with no time limit."]);
  assert.deepEqual(endingSentences(strict), [
    "If the team ends, nobody has rights any more to what they hold of it. Nothing is removed from a device by itself.",
    "The team keeps its material for 90 days.",
  ]);
});

test("the history says who each change was about, who made it and who else signed", () => {
  const past = (over: Partial<Past>): Past => ({ number: 1, act: "add", by: ME, at: 0, about: SAM, roles: ["member"], tool: null, signed_by: [ME, SAM], note: null, brought: null, changed: null, ...over });
  assert.equal(pastWord("add"), "Joined");
  assert.equal(pastLine(past({}), ME, known), "@sam, member · Invited by You");
  assert.equal(pastLine(past({ act: "remove", roles: [], by: SAM, about: DANA, signed_by: [SAM, ME] }), ME, known), `${nameOf(DANA, ME, known)} · By @sam · Also signed by You`);
  assert.equal(pastLine(past({ act: "leave", by: SAM, about: null, roles: [], signed_by: [SAM] }), ME, known), "@sam");
  assert.equal(pastLine(past({ act: "give_role", roles: ["owner"], signed_by: [ME] }), ME, known), "@sam, owner · By You");
  assert.equal(pastLine(past({ act: "pause_tool", about: null, roles: [], tool: "app:your-own-ai:gcloud", by: SAM, signed_by: [SAM] }), ME, known), "gcloud · By @sam");
  assert.equal(pastWord("something_new"), "A change to the team");
  assert.deepEqual(pastSentence(past({}), ME, known), ["@sam joined", "Invited by You"]);
  assert.deepEqual(pastSentence(past({ act: "leave", by: ME, about: null, roles: [], signed_by: [ME] }), ME, known), ["You left", ""]);
  assert.deepEqual(pastSentence(past({ act: "give_role", roles: ["owner"], signed_by: [ME] }), ME, known), ["@sam got the role owner", "By You"]);
  assert.deepEqual(pastSentence(past({ act: "pause_tool", about: null, roles: [], tool: "app:your-own-ai:gcloud", by: SAM, signed_by: [SAM] }), ME, known), ["Tool paused", "gcloud · By @sam"]);
});

test("roles are offered only to one who may give them, and never a member's last role to take", () => {
  const team = {
    people: [
      { did: ME, ai: false, roles: ["owner", "member"] },
      { did: SAM, ai: false, roles: ["member"] },
      { did: DANA, ai: true, roles: ["member"] },
    ],
    i_may: ["give_role"],
    can_give: ["owner", "member"],
  } as unknown as Team;
  assert.deepEqual(roleChoices(team, SAM), [{ role: "owner", has: false }]);
  assert.deepEqual(roleChoices(team, ME), [{ role: "owner", has: true }, { role: "member", has: true }]);
  assert.deepEqual(roleChoices(team, DANA), []);
  assert.deepEqual(roleChoices({ ...team, i_may: [] } as Team, SAM), []);
});

test("an AI's end date reads as a date, and says so once it has passed", () => {
  const at = Date.UTC(2027, 0, 15, 12);
  assert.equal(untilText(null, at), "");
  const day = new Date(at).toLocaleDateString("en-US", { day: "numeric", month: "short", year: "numeric" });
  assert.equal(untilText(at, at - 1000), `In the team until ${day}`);
  assert.equal(untilText(at, at + 1000), `Its time in the team ended ${day}`);
});

test("a team a person is no longer in says how that came about, and what they keep", () => {
  const at = Date.UTC(2027, 2, 12, 12);
  const day = new Date(at).toLocaleDateString("en-US", { day: "numeric", month: "long", year: "numeric" });
  const past = (over: Partial<Past>): Past => ({ number: 4, act: "remove", by: SAM, at, about: ME, roles: [], tool: null, signed_by: [SAM], note: null, brought: null, changed: null, ...over });
  assert.equal(pastTeamLine(team({ history: [past({})] }), known), "", "still in the team as this Vault reads it");
  const removed = team({ in_team: false, history: [past({}), past({ number: 2, act: "remove", about: DANA })] });
  assert.equal(pastTeamLine(removed, known), `You were removed from Acme on ${day} by @sam.`);
  assert.equal(teamLine(removed), "A past team");
  assert.equal(pastTeamLine(team({ in_team: false, history: [past({ act: "leave", by: ME, about: null })] }), known), `You left Acme on ${day}.`);
  assert.equal(pastTeamLine(team({ in_team: false, history: [past({ about: DANA })] }), known), "", "someone else's removal says nothing about me");
  assert.equal(pastTeamLine(team({ in_team: false, waiting: "soon", history: [past({})] }), known), "");
  const strict = keptSentences({ added: "team_keeps", received: "no_rights", when_ended: "no_rights", keep_days: 90 }).join(" ");
  assert.ok(/no rights/.test(strict) && !/guarantee|legally|binding|deleted for ever/i.test(strict), strict);
  assert.equal(keptSentences({ added: "goes_with_them", received: "keep", when_ended: "keep", keep_days: null })[0], "What you added went with you. The team does not keep it.");
});

test("the setup reads as sentences, filled in and after each answer is changed", () => {
  const people = [{ did: SAM, name: "@sam" }, { did: DANA, name: "Dana" }];
  assert.deepEqual(setupSentences(SETUP_FILLED, people), [
    "Whoever holds the role owner runs the team. Now that is you. Everyone else holds the role member.",
    "Any one owner can remove someone.",
    "Someone who leaves or is removed keeps a copy of what they added.",
    "If you cannot act, @sam takes over after 30 days.",
    "Any person in the team can pause an AI that is in it.",
  ]);
  assert.equal(setupSentences(SETUP_FILLED, [])[3], "If you cannot act, the first person you add takes over after 30 days.");
  assert.deepEqual(setupSentences({ ...SETUP_FILLED, remove: "every_owner", added: "goes_with_them", successor: DANA, after_days: 90, pause: "owners" }, people).slice(1), [
    "Removing someone takes every owner.",
    "Someone who leaves or is removed takes what they added with them.",
    "If you cannot act, Dana takes over after 90 days.",
    "Only an owner can pause an AI that is in the team.",
  ]);
  assert.equal(setupSentences({ ...SETUP_FILLED, added: "team_keeps" }, people)[2], "Someone who leaves or is removed has no rights any more to what they added.");
  assert.equal(setupSentences({ ...SETUP_FILLED, successor: "did:flowsta:ugone" }, people)[3], "If you cannot act, @sam takes over after 30 days.", "someone taken off the list is not who takes over");
  assert.equal(setupSentences({ ...SETUP_FILLED, kind: "equals" }, people)[0], "Everyone runs the team together, in one role.");
});

test("several owners, the team's own names for its roles, and its own word for what it is", () => {
  const people = [{ did: SAM, name: "@sam" }, { did: DANA, name: "Dana" }];
  const board = { ...SETUP_FILLED, kind: "owners" as const, owners: [SAM], owner_name: " Steward ", member_name: "Working Member", is_a: " a cooperative ", pause: "owners" as const };
  assert.deepEqual(setupSentences(board, people), [
    "It calls itself a cooperative. That is a name: it changes no rule.",
    "Those who hold the role steward run the team and decide together. Now that is you and @sam. Everyone else holds the role working member.",
    "Any one steward can remove someone.",
    "Someone who leaves or is removed keeps a copy of what they added.",
    "If one of you cannot act, the others can replace them after 30 days.",
    "Only a steward can pause an AI that is in the team.",
  ]);
  assert.equal(setupSentences({ ...board, owners: [SAM, DANA] }, people)[1], "Those who hold the role steward run the team and decide together. Now that is you, @sam and Dana.");
  assert.equal(setupSentences({ ...board, owners: [] }, people)[1], "Whoever holds the role steward runs the team. Now that is you. Everyone else holds the role working member.", "nobody picked yet: one owner");
  assert.equal(setupSentences({ ...board, kind: "equals" }, people)[0], "It calls itself a cooperative. That is a name: it changes no rule.");
  assert.deepEqual([roleNameOf(null, "owner"), roleNameOf("  ", "owner"), roleNameOf("Board  Member", "owner")], ["owner", "owner", "board_member"]);
  assert.ok(IS_A_OFFERED.includes("an organization"));
});

test("what changes later says where it stands, and who can confirm it", () => {
  const later = (over: Partial<Later>): Later => ({ id: "everyone_runs_it", says: "Once every holder of the role owner confirms that the cooperative is registered, everyone in the team runs it together.", when: "confirmed", from: null, people: null, by: { every_person: false, roles: ["owner"], people: [] }, needed: null, share: null, state: "to_come", can_confirm: [ME, SAM], i_can_confirm: true, ...over });
  // Someone who can confirm it has the button, and no line beside it.
  assert.equal(laterLine(later({}), ME, known), "");
  assert.equal(laterLine(later({ i_can_confirm: false, can_confirm: [SAM] }), ME, known), "@sam can confirm it.");
  assert.equal(laterLine(later({ i_can_confirm: false, can_confirm: [] }), ME, known), "Nobody in the team can confirm this right now.");
  assert.equal(laterLine(later({ when: "people", people: 5, by: null }), ME, known), "It happens by itself, with the change that brings the team to that size.");
  assert.equal(laterLine(later({ when: "date", from: Date.UTC(2027, 2, 3), by: null }), ME, known), "It happens by itself from March 3, 2027, when that day starts (UTC).");
  assert.equal(laterLine(later({ state: "in_force" }), ME, known), "In force now.");
  assert.equal(laterLine(later({ state: "came" }), ME, known), "Came into force earlier.");
  assert.match(laterLine(later({ state: "passed_over" }), ME, known), /no longer comes/);
  // In the history: the change that confirmed it, and a change that brought one by itself.
  const past = (over: Partial<Past>): Past => ({ number: 2, act: "happened", by: ME, at: 0, about: null, roles: [], tool: null, signed_by: [ME, SAM], note: null, brought: "Once the team has 3 people, everyone in the team runs it together.", changed: null, ...over });
  assert.equal(pastWord("happened"), "A later part of the agreement came into force");
  assert.equal(pastLine(past({}), ME, known), "Once the team has 3 people, everyone in the team runs it together. · By You · Also signed by @sam");
  assert.equal(pastLine(past({ act: "add", about: SAM, roles: ["member"] }), ME, known), "@sam, member · Invited by You · With it: Once the team has 3 people, everyone in the team runs it together.");
  assert.equal(changeWord("happened"), "Confirm that this has happened");
  // At setup: the sentence a person reads before they sign.
  const people = [{ did: SAM, name: "@sam" }];
  assert.ok(!setupSentences(SETUP_FILLED, people).some((sentence) => sentence.includes("runs it together")));
  const step = (over: Partial<Step>): Step => ({ ...newStep(2, false), ...over });
  assert.deepEqual(newStep(2, false), { when: "people", date: null, day: "", people: 5, what: null, run: "everyone", decide: "two_thirds", remove: null });
  assert.ok(setupSentences({ ...SETUP_FILLED, later: [step({})] }, people).includes("Once the team has 5 people, everyone in the team runs it together, and changing the agreement or ending the team takes two thirds of the team. Nobody signs again for that."));
  assert.ok(setupSentences({ ...SETUP_FILLED, later: [step({ when: "confirmed", people: null, what: " the cooperative is registered. ", decide: "all" })] }, people).includes("Once every owner confirms that the cooperative is registered, everyone in the team runs it together. Nobody signs again for that."));
  // Several steps, each said from what the one before leaves.
  const several = setupSentences({ ...SETUP_FILLED, everyone_signs: true, later: [step({ when: "confirmed", people: null, what: "the cooperative is registered", run: "owners", decide: null, remove: "every_owner" }), step({ people: 8 }), step({ people: 20, decide: "more_than_half" }), step({ people: 30, decide: null })] }, people);
  assert.deepEqual(several.slice(-5), [
    "A new version of the agreement is also signed by every person in the team.",
    "Once every owner confirms that the cooperative is registered, removing someone takes all of those who run it. Nobody signs again for that.",
    "Once the team has 8 people, everyone in the team runs it together, and changing the agreement or ending the team takes two thirds of the team. Nobody signs again for that.",
    "Once the team has 20 people, changing the agreement or ending the team takes more than half of the team. Nobody signs again for that.",
    "Once the team has 30 people, nothing changes yet: say what does.",
  ]);
  assert.ok(setupSentences({ ...SETUP_FILLED, kind: "owners", owners: [SAM], decide: "two_thirds" }, people).includes("Changing the agreement or ending the team takes two thirds of those who hold the role owner."));
  // What the Vault is sent carries no field of the page's own.
  assert.deepEqual(stepsOut([step({ when: "date", day: "2028-01-31", date: Date.UTC(2028, 0, 31), people: null })]), [{ when: "date", date: Date.UTC(2028, 0, 31), people: null, what: null, run: "everyone", decide: "two_thirds", remove: null }]);
});

test("an ask to pause says who asks and what, and is offered only to someone who cannot pause it", () => {
  assert.equal(pauseAskTitle({ by: SAM, what: "app:your-own-ai:gcloud", ai: false, why: null, at: 0 }, ME, known), `@sam asks you to pause ${toolName("app:your-own-ai:gcloud")}`);
  assert.match(pauseAskTitle({ by: SAM, what: DANA, ai: true, why: "it is looping", at: 0 }, ME, known), /^@sam asks you to pause /);
  const thing = { paused_by: null as string | null, can_pause: [SAM], i_can_pause: false };
  assert.equal(canAskToPause(thing, ME), true);
  assert.equal(canAskToPause({ ...thing, i_can_pause: true, can_pause: [ME, SAM] }, ME), false, "they pause it themselves");
  assert.equal(canAskToPause({ ...thing, paused_by: SAM }, ME), false, "it is paused already");
  assert.equal(canAskToPause({ ...thing, can_pause: [] }, ME), false, "there is nobody to ask");
});

test("a share is said in words wherever a count is", () => {
  const shared = held({ how: "ask", ask: { ...ask, needed: null, share: "two_thirds" } });
  assert.match(heldShort(shared), /two thirds of those who can must say yes$/);
  assert.ok(heldSentences(shared).some((sentence) => sentence.startsWith("Two thirds of the people who are each an owner must say yes, counted as they are that day.")));
});

test("a wait to replace an owner says who began it and what happens when", () => {
  const wait = { start: "s", owner: SAM, takes: DANA, by: DANA, days: 30, began: null as number | null, over_at: null as number | null, i_may_finish: false, i_may_cancel: false };
  const sam = nameOf(SAM, ME, []);
  const dana = nameOf(DANA, ME, []);
  assert.deepEqual(replacingLines(wait, ME, [], 0, false), [`${dana} says ${sam} can no longer take part.`, "The wait of 30 days starts once the network has confirmed when this began. The day shows here by itself, usually after several minutes, sometimes longer."]);
  assert.equal(replacingLines(wait, ME, [], 0, false, true)[1], `The wait of 30 days starts once ${sam}'s own Vault has seen this. The day shows here by itself, usually several minutes after they are online.`);
  assert.equal(replacingLines({ ...wait, owner: ME }, ME, [], 0, false, true)[1], "The wait of 30 days starts once the network has confirmed when this began. The day shows here by itself, usually after several minutes, sometimes longer.");
  assert.equal(replacingLines({ ...wait, by: ME }, ME, [], 0, false)[0], `You say ${sam} can no longer take part.`);
  const began = Date.UTC(2027, 0, 5);
  const over = began + 30 * 86400000;
  const timed = { ...wait, began, over_at: over };
  const running = replacingLines(timed, ME, [], began + 1000, false)[1];
  assert.ok(running.startsWith("From ") && running.endsWith(`2027, ${dana} takes over their roles and ${sam} is away, not counted until they say they are back, unless ${sam} cancels this first.`), running);
  assert.ok(replacingLines(timed, ME, [], over + 1, false)[1].startsWith("The wait of 30 days is over: "));
  // The owner in question reads it as theirs to cancel; with nobody named, they only leave.
  const mine = replacingLines({ ...timed, owner: ME, takes: null }, ME, [], began + 1000, false);
  assert.ok(mine[0].endsWith("says you can no longer take part."), mine[0]);
  assert.ok(mine[1].endsWith("2027, you are away, not counted until you say you are back, unless you cancel this first."), mine[1]);
  // Whoever takes over reads it as theirs.
  assert.ok(replacingLines({ ...timed, takes: ME }, ME, [], began + 1000, false)[1].includes(", you take over their roles and "));
  // Once its end is made, it waits for the network's time.
  assert.equal(replacingLines(timed, ME, [], over + 1, true)[1], TIME_WAIT);
});

test("a day for a later change is a real day after today, read as the start of that day in UTC", () => {
  const now = Date.UTC(2027, 0, 5, 12);
  assert.equal(parseDay("2028-01-31", now), Date.UTC(2028, 0, 31));
  assert.equal(parseDay(" 2027-01-06 ", now), Date.UTC(2027, 0, 6));
  for (const bad of ["2027-01-05", "2026-12-31", "2027-02-30", "31/01/2028", "2028-1-31", ""]) assert.equal(parseDay(bad, now), null, bad);
  assert.equal(dayWords(Date.UTC(2027, 11, 28)), "December 28, 2027");
  const later: Step[] = [{ ...newStep(2, false), when: "date", date: Date.UTC(2027, 11, 28), people: null, decide: "all" }];
  assert.ok(setupSentences({ ...SETUP_FILLED, later }, []).some((line) => line.startsWith("From December 28, 2027 (the start of that day, UTC), everyone in the team runs it together.")));
});

test("a later part whose change is made says it waits for the network's time", () => {
  const later: Later = { id: "e1", says: "From December 28, 2027 (the start of that day, UTC), everyone runs it.", when: "date", from: Date.UTC(2027, 11, 28), people: null, by: null, needed: null, share: null, state: "to_come", can_confirm: [], i_can_confirm: false };
  assert.equal(laterLine(later, ME, []), "It happens by itself from December 28, 2027, when that day starts (UTC).");
  const made = { act: "happened", by: SAM, placed_at: 1, event: "e1", start: null };
  assert.equal(laterLine(later, ME, [], [made]), TIME_WAIT);
  assert.equal(laterLine(later, ME, [], [{ ...made, event: "e2" }]), "It happens by itself from December 28, 2027, when that day starts (UTC).");
  assert.equal(laterLine({ ...later, state: "in_force" }, ME, [], [made]), "In force now.");
});

test("an invite says which later part holds now, then what is still to come", () => {
  const parts = [
    { state: "came" as const, says: "One" },
    { state: "to_come" as const, says: "Three" },
    { state: "in_force" as const, says: "Two" },
    { state: "passed_over" as const, says: "Zero" },
  ];
  assert.deepEqual(inviteLater(parts), ["In force now: Two", "Later: Three"]);
  assert.deepEqual(inviteLater([]), []);
});

test("adding an app: one power changes hands, and the line says whose words they are", () => {
  const app = {
    app: "notes",
    powers: [
      { power: "app:notes:pin", says: "Pin a note", who: "everyone" as const },
      { power: "app:notes:clear", says: "Clear the board", who: "run" as const },
    ],
  };
  assert.deepEqual(
    withWho(app, "app:notes:pin", "run").powers.map((one) => one.who),
    ["run", "run"],
  );
  assert.deepEqual(
    withWho(app, "app:notes:clear", "anything else").powers.map((one) => one.who),
    ["everyone", "run"],
  );
  const offer = { setup: app, name: "Notes", by: "Notes Ltd", added: false, gained: [] as string[] };
  assert.equal(appBy(offer), "Notes, from Notes Ltd. These are the app's own words for what it lets people do.");
  assert.equal(
    appBy({ ...offer, by: null, added: true }),
    "Notes. This team has it already. These are the app's own words for what it lets people do now.",
  );
  // An app the team has that offers more since: named where it is added to, and in one line on the team's page.
  assert.equal(
    appBy({ ...offer, by: null, added: true, gained: ["Clear the board"] }),
    "Notes. This team has it already, and the app has come to offer more since: \"Clear the board\". These are the app's own words for what it lets people do now.",
  );
  assert.equal(
    appNewsLine({ name: "Notes", gained: ["Clear the board"] }),
    'Notes now also offers "Clear the board". Nobody in this team has it until the agreement says who.',
  );
  assert.equal(
    appNewsLine({ name: "Notes", gained: ["Clear the board", "Pin a note", "Archive"] }),
    'Notes now also offers "Clear the board", "Pin a note" and "Archive". Nobody in this team has these until the agreement says who.',
  );
});

test("a computer that keeps copies says what it does and who added it", () => {
  assert.equal(keeperLine(null, ME, known), "Keeps copies and reads none of it.");
  assert.equal(keeperLine(ME, ME, known), "Keeps copies and reads none of it. Added by you.");
  assert.equal(keeperLine(SAM, ME, known), "Keeps copies and reads none of it. Added by @sam.");
});

test("the computer asked to keep copies reads who asks, then what it keeps", () => {
  const ask = { team: "t", by: SAM, asked_at: 1, agreed: false, homes: 1, records: 0 };
  assert.match(keptLine(ask, ME, known), /^@sam asks this device to keep copies for a team\./);
  assert.match(keptLine(ask, ME, known), /never given the team's key/);
  assert.equal(
    keptLine({ ...ask, agreed: true, records: 1 }, ME, known),
    "Keeping copies for a team, asked by @sam: 1 record. None of it can be read here.",
  );
  assert.match(keptLine({ ...ask, agreed: true, records: 12 }, ME, known), /: 12 records\./);
});

test("a team's secret says who can use it, where it stands, and who no longer may", () => {
  const known = [{ did: "did:flowsta:sam", username: "sam" }] as never;
  const secret = { name: "deploy_key", who: "everyone" as const, set: false, set_by: null, set_at: null, i_can_use: true, i_can_set: true, here: false, waiting: [], no_longer: [], paused: false };
  assert.equal(secretLine(secret, "did:flowsta:me", known), "Everyone in the team can use it. No value yet.");
  const at = Date.UTC(2028, 0, 5);
  const set = { ...secret, who: "run" as const, set: true, set_by: "did:flowsta:sam", set_at: at, here: true };
  assert.equal(secretLine(set, "did:flowsta:me", known), "Those who run the team can use it. @sam set it on January 5, 2028.");
  assert.match(secretLine({ ...set, here: false }, "did:flowsta:me", known), /reaches this Vault once/);
  assert.equal(secretNoLonger(set, "did:flowsta:me", known), null);
  assert.match(secretNoLonger({ ...set, no_longer: ["did:flowsta:sam"] }, "did:flowsta:me", known) ?? "", /^@sam had this value and can no longer use it here\./);
  assert.equal(secretNoLonger({ ...set, i_can_set: false, no_longer: ["did:flowsta:sam"] }, "did:flowsta:me", known), null);
  assert.equal(secretName("  Deploy Key-2! "), "deploy_key_2");
  assert.equal(secretUseLine({ name: "deploy_key", by: "did:flowsta:me", at, command: "/usr/bin/sh" }, "did:flowsta:me", known), "You used deploy_key on January 5, 2028");
});

test("a command that runs without asking says who runs it and until when", () => {
  const line = standingLine({ id: "a", team: "t", secret: "deploy_key", app_name: "flowsta", command: "/usr/bin/sh deploy.sh", cwd: "/srv", until: Date.UTC(2028, 0, 5, 15, 40) });
  assert.match(line, /^flowsta runs this without asking until \d{1,2}[:.]\d{2}/);
});

test("the teams question says who asks, for what, and what they will not see", () => {
  const base = { id: "1", app_name: "flowsta", origin: null };
  const app = teamAccessWords({ ...base, app_name: "ProofPoll" });
  assert.equal(app.title, "Let ProofPoll see your teams that use it?");
  assert.equal(app.yes, "Allow");
  const all = teamAccessWords({ ...base, all: true });
  assert.equal(all.title, "Let flowsta see your teams?");
  assert.ok(all.from.includes("It will not see who else is in a team."));
  const change = teamAccessWords({ ...base, team: "Acme", change: "Invite @kim to “Acme” as member." });
  assert.equal(change.title, "Invite @kim to “Acme” as member.");
  assert.ok(change.from.includes("flowsta asks you to make this change to Acme."));
  assert.equal(change.yes, "Do it");
});

test("a program asks for a secret to be supplied: the words say who never sees it, and when a value is replaced", () => {
  const base = { id: "r1", app_name: "flowsta", origin: null, team: "Tool Co", secret: "deploy_key" };
  const fresh = secretSetWords(base);
  assert.equal(fresh.title, `Supply Tool Co's secret ${secretName("deploy_key")}?`);
  assert.ok(fresh.from.includes("flowsta is told that it was set and never sees it."));
  assert.ok(!fresh.from.includes("takes the place"));
  assert.equal(fresh.yes, "Set it");
  assert.ok(fresh.warning.startsWith("People in Tool Co who can use this secret will be able to read what you give here."));
  assert.ok(fresh.warning.includes("Never give your Vault password or your recovery phrase."));
  const again = secretSetWords({ ...base, is_set: true });
  assert.equal(again.title, `Change Tool Co's secret ${secretName("deploy_key")}?`);
  assert.ok(again.from.endsWith("It takes the place of the value set now."));
  assert.equal(again.yes, "Change it");
});

test("who takes over is read from its answer and written back as one", async () => {
  const { takeoverKind, takeoverAnswer } = await import("./teams");
  assert.equal(takeoverKind("nobody_yet"), "nobody_yet");
  assert.equal(takeoverKind(undefined), "nobody_yet");
  assert.equal(takeoverKind({ named: "did:flowsta:a", after_days: 30 }), "named");
  assert.equal(takeoverKind({ the_others: true, after_days: 14 }), "the_others");
  assert.equal(takeoverAnswer("nobody_yet", "", ""), "nobody_yet");
  assert.deepEqual(takeoverAnswer("the_others", "", "14"), { the_others: true, after_days: 14 });
  assert.deepEqual(takeoverAnswer("named", "did:flowsta:a", "30"), { named: "did:flowsta:a", after_days: 30 });
  // No answer while nobody is chosen, or the days are not a whole number above none.
  assert.equal(takeoverAnswer("named", "", "30"), null);
  assert.equal(takeoverAnswer("the_others", "", "1.5"), null);
  assert.equal(takeoverAnswer("the_others", "", "0"), null);
  assert.equal(takeoverAnswer("the_others", "", "soon"), null);
});

test("whether a change is shown first is read from its answer and written back as one", async () => {
  const { shownKind, shownAnswer } = await import("./teams");
  assert.equal(shownKind("said"), "said");
  assert.equal(shownKind({ notice_days: 2, holds_days: 7 }), "holds");
  assert.equal(shownKind({ notice_days: 2, stops: true }), "stops");
  assert.equal(shownAnswer("said", "", ""), "said");
  assert.deepEqual(shownAnswer("holds", "2", "7"), { notice_days: 2, holds_days: 7 });
  assert.deepEqual(shownAnswer("stops", "3", ""), { notice_days: 3, stops: true });
  // No answer while a number is missing, none, too many, or the hold is the shorter of the two.
  assert.equal(shownAnswer("holds", "2", ""), null);
  assert.equal(shownAnswer("holds", "0", "7"), null);
  assert.equal(shownAnswer("holds", "8", "7"), null);
  assert.equal(shownAnswer("stops", "91", ""), null);
});

test("a change shown to the team first says where it stands", () => {
  const shown = { state: "shown" as const, days: 2, from: null, objections: [] };
  assert.equal(shownLine(shown, []), "It is shown to the team for 2 days before it is made. The day shows here by itself, usually several minutes after someone else in the team is online. It is made at once if every person in the team signs.");
  assert.match(shownLine({ ...shown, days: 1 }, []), /for 1 day before/);
  const at = Date.UTC(2027, 0, 9, 12);
  const day = new Date(at).toLocaleDateString("en-US", { day: "numeric", month: "long", year: "numeric" });
  assert.equal(shownLine({ ...shown, days: 7, from: at }, ["Dana"]), `Dana objected. Shown to the team. It can be made from ${day}, or at once if every person in the team signs.`);
  assert.equal(shownLine({ ...shown, state: "stopped" }, ["You", "Dana"]), "You and Dana objected. The team's agreement says it is not made while someone objects.");
  assert.match(shownLine({ ...shown, state: "not_shown" }, []), /starts by itself/);
});

test("an invited person reads when they would join", () => {
  assert.equal(joinsWhen({ shown_days: null }), "");
  assert.equal(joinsWhen({ shown_days: 2 }), "This team shows a new member to everyone in it for 2 days before they join. It is sooner if everyone in the team signs.");
  assert.match(joinsWhen({ shown_days: 1 }), /for 1 day before/);
  assert.match(joiningLine({ shown_days: null }), /^You accepted\. The team shows up here/);
  assert.match(joiningLine({ shown_days: 2 }), /^You accepted\. This team shows a new member/);
  assert.match(joiningLine({ shown_days: 2, problem: "It does not sign it." }), /^You accepted\. The team's agreement holds something/);
});

test("what someone said of a waiting change reads as one line", () => {
  assert.equal(saidLine({ by: SAM, says: "support", words: null, at: 1 }, "@sam"), "@sam · Support");
  assert.equal(saidLine({ by: SAM, says: "concern", words: "Too soon", at: 1 }, "You"), "You · Concern: “Too soon”");
});

test("the sentences of an agreement sit under a few headings, none of them empty", () => {
  const ids = ["run", "title", "is", "role.member", "needed.add_member", "needed.name", "cannot_act", "objection", "pause.ais", "keeping.added", "keeping.when_ended"];
  const groups = ruleGroups(ids.map((id) => ({ id })));
  assert.deepEqual(groups.map((group) => [group.heading, group.sentences.map((s) => s.id)]), [
    ["Name", ["title", "is"]],
    ["Who does what", ["run", "role.member"]],
    ["Deciding", ["needed.add_member", "needed.name", "cannot_act", "objection"]],
    ["Leaving and ending", ["keeping.added", "keeping.when_ended"]],
    ["AIs and apps", ["pause.ais"]],
  ]);
  assert.equal(ruleGroups([{ id: "later.x" }])[0].heading, "What changes later");
});

test("a role whose time has ended says so beside the person who holds it, and only then", () => {
  const held = [{ role: "committee", until: 2000 }];
  assert.equal(rolesLine(["member", "committee"], held, 1999), "member and committee");
  assert.equal(rolesLine(["member", "committee"], held, 2000), "member and committee (time ended)");
  assert.equal(rolesLine(["member"], held, 5000), "member");
  assert.equal(rolesLine(["member"], [], 5000), "member");
  assert.equal(heldUntilDay({ until: "2027-06-30" }), "2027-06-30");
  assert.equal(heldUntilDay("no_end"), "");
  assert.equal(heldUntilDay(undefined), "");
  assert.equal(changeWord("renew_role"), "Renew a role");
  assert.equal(pastWord("end_term"), "A role's time ended");
  assert.equal(changeWord("renew_member"), "Keep someone in the team longer");
  assert.equal(changeWord("suspend"), "Suspend a member");
  assert.deepEqual([noticeAnswer("none", "7"), noticeAnswer("days", "7"), noticeAnswer("days", "0"), noticeAnswer("days", "soon")], ["none", 7, null, null]);
  assert.deepEqual(
    [teamEndsAnswer("none", "", "", ""), teamEndsAnswer("day", "2027-06-30", "", ""), teamEndsAnswer("people", "", "3", "14"), teamEndsAnswer("both", "2027-06-30", "3", "14"), teamEndsAnswer("day", "soon", "", ""), teamEndsAnswer("people", "", "1", "14"), teamEndsAnswer("people", "", "3", "400")],
    ["none", { on: "2027-06-30", below: null, after_days: null }, { on: null, below: 3, after_days: 14 }, { on: "2027-06-30", below: 3, after_days: 14 }, null, null, null],
  );
  const last = Date.UTC(2027, 6, 1);
  assert.equal(teamEndsLine({ on: last, below: null, after_days: null, people: 4, too_few: false, too_few_until: null }, last - 60 * 86400000), null);
  assert.equal(teamEndsLine({ on: last, below: null, after_days: null, people: 4, too_few: false, too_few_until: null }, last - 86400000), "The team's last day is June 30, 2027. Its agreement can be changed to keep it going.");
  assert.equal(teamEndsLine({ on: null, below: 3, after_days: 14, people: 2, too_few: true, too_few_until: last }, 0), "The team has fewer than 3 people. It ends after June 30, 2027 unless someone joins.");
  assert.equal(teamEndsLine({ on: null, below: 3, after_days: 14, people: 2, too_few: true, too_few_until: null }, 0), "The team has fewer than 3 people. It ends after 14 days like this unless someone joins. The day shows here by itself.");
  assert.deepEqual([leaveNoticeAnswer("none", "", "30"), leaveNoticeAnswer("everyone", "", "30"), leaveNoticeAnswer("role", "owner", "30"), leaveNoticeAnswer("role", "", "30"), leaveNoticeAnswer("everyone", "", "0")], ["none", { days: 30, roles: [] }, { days: 30, roles: ["owner"] }, null, null]);
  const canFrom = Date.UTC(2027, 1, 5, 12);
  assert.equal(noticeLine({ who: "did:x", days: 30, from: null, until: null }, "Dana", 0), "Dana said they will leave. They can leave 30 days after someone else's Vault has seen that. The day shows here by itself, usually several minutes after someone else in the team is online.");
  assert.equal(noticeLine({ who: "did:x", days: 30, from: canFrom, until: canFrom + 30 * 86400000 }, "You", canFrom), "You said you will leave. You can leave now.");
  assert.match(noticeLine({ who: "did:x", days: 30, from: canFrom, until: canFrom + 30 * 86400000 }, "Dana", canFrom - 1), /^Dana said they will leave\. They can leave from /);
  assert.equal(noticeLine({ who: "did:x", days: 30, from: canFrom, until: canFrom + 1 }, "You", canFrom + 2), "You said you will leave. That was long ago, so it has to be said again.");
  assert.deepEqual([tieAnswer("none", "did:x", "7"), tieAnswer("named", "did:x", "7"), tieAnswer("named", "", "7"), tieAnswer("named", "did:x", "0")], ["none", { who: "did:x", after_days: 7 }, null, null]);
  const from = Date.UTC(2027, 0, 20, 12);
  assert.match(tieLine({ who: "did:x", days: 3, from: 5 }, "You", true, 9), /and you have settled it/);
  assert.equal(tieLine({ who: "did:x", days: 7, from: null }, "Dana", false, 0), "Exactly half have signed. Dana can settle it once the team has seen it for 7 days. The day shows here by itself, usually several minutes after someone else in the team is online.");
  assert.match(tieLine({ who: "did:x", days: 7, from }, "Dana", false, from - 1), /^Exactly half have signed\. Dana can settle it from /);
  assert.equal(tieLine({ who: "did:x", days: 7, from }, "Dana", false, from), "Exactly half have signed. Dana can settle it now by signing.");
  assert.equal(pastWord("unsuspend"), "Suspension lifted");
  assert.equal(pastWord("end_member"), "Their time in the team ended");
  const now = Date.UTC(2027, 5, 1, 12);
  assert.equal(lastDay("2027-06-30", now), Date.UTC(2027, 6, 1) - 1);
  assert.equal(lastDay("2027-06-01", now), Date.UTC(2027, 5, 2) - 1, "today is a day still to come until it ends");
  assert.equal(lastDay("2027-05-31", now), null);
  assert.equal(lastDay("soon", now), null);
  assert.equal(memberUntilLine({}, now), "");
  assert.equal(memberUntilLine({ until: Date.UTC(2027, 6, 1) - 1 }, now), "In the team until June 30, 2027");
  assert.equal(memberUntilLine({ until: Date.UTC(2027, 4, 2) - 1 }, now), "Their last day was May 1, 2027");
  assert.equal(memberUntilLine({ until: Date.UTC(2027, 4, 2) - 1, kept: true }, now), "Their last day was May 1, 2027 · They stay until someone else can run the team");
});

test("joining by link: what the Teams list says about an ask, and until when a link works", () => {
  assert.equal(askedLine({ title: "Riverside Club", state: "declined" }), "Riverside Club did not let you in");
  assert.equal(askedLine({ title: "", state: "declined" }), "The team did not let you in");
  assert.match(askedLine({ title: "Riverside Club", state: "asked" }), /^You asked to join\./);
  assert.match(askedLine({ title: "Riverside Club", state: "entering" }), /^Joining\. This usually takes several minutes .* finishes by itself\.$/);
  assert.equal(askedLine({ title: "Riverside Club", state: "lapsed" }), "Joining did not go through. Open the link again.");
  assert.match(linkEndsLine(Date.UTC(2027, 2, 15, 12)), /^Works until .*2027/);
});

test("asking for another look is a count, and a day that comes soon is said to those who can change the agreement", () => {
  const look = { asked: [SAM], needed: 2, of: 20, marked: false, i_may_ask: true, i_may_answer: false };
  assert.equal(lookLine(look), "1 of 20 ask for another look at the agreement. At 2, those who can change it look at it again.");
  assert.equal(lookLine({ ...look, asked: [SAM, DANA], marked: true }), "2 of 20 ask for another look at the agreement. Those who can change it are asked to look at it again.");
  assert.equal(changeWord("looked"), "Say the agreement was looked at again");

  const day = 24 * 60 * 60 * 1000;
  const now = Date.UTC(2027, 5, 20);
  const ends = [{ rule: "needed.remove_member", at: Date.UTC(2027, 6, 1), says: "s" }, { rule: "objection", at: Date.UTC(2027, 8, 1), says: "t" }];
  assert.deepEqual(endsSoon(team({ ends, i_may: ["change_agreement"] }), now).map((end) => end.rule), ["needed.remove_member"]);
  assert.deepEqual(endsSoon(team({ ends, i_may: [] }), now), []);
  assert.deepEqual(endsSoon(team({ ends, i_may: ["change_agreement"] }), Date.UTC(2027, 6, 1)), []);

  const people = [{ did: SAM, ai: false, keeper: false, added_by: null, roles: ["committee"] }];
  const held_until = [{ role: "committee", until: Date.UTC(2027, 6, 1) }, { role: "treasurer", until: Date.UTC(2027, 6, 1) }];
  assert.deepEqual(rolesEndingSoon(team({ held_until, people, i_may: ["change_agreement"] }), now).map((role) => role.line), ["The time for the role committee ends on June 30, 2027."]);
  assert.deepEqual(rolesEndingSoon(team({ held_until, people, i_may: ["change_agreement"] }), now + 12 * day).map((role) => role.line), ["The time for the role committee ended on June 30, 2027."]);
  assert.deepEqual(rolesEndingSoon(team({ held_until, people, i_may: ["change_agreement"] }), now - 30 * day), []);
  assert.deepEqual(rolesEndingSoon(team({ held_until, people, i_may: [] }), now), []);
});

test("a change counted by steps shows each step's own count", () => {
  assert.equal(signedLine({ have: 1, needed: 2 }), "1 of 2 signed");
  assert.equal(signedLine({ have: 1, needed: 2, steps: [] }), "1 of 2 signed");
  const steps = [
    { roles: ["shareholder"], named: 0, confirms: null, have: 1, needed: 2, passed_over: false },
    { roles: ["director"], named: 0, confirms: null, have: 1, needed: 3, passed_over: false },
    { roles: ["observer"], named: 0, confirms: null, have: 0, needed: 0, passed_over: true },
    { roles: ["auditor"], named: 0, confirms: "The audit was done.", have: 0, needed: 1, passed_over: false },
  ];
  assert.equal(signedLine({ have: 2, needed: 6, steps }), "1 of 2 with the role shareholder · 1 of 3 with the role director · 0 of 1 with the role auditor to confirm");
});

test("a rule's steps: read from its answer, and one more added", () => {
  assert.deepEqual(ruleSteps("all"), []);
  assert.deepEqual(ruleSteps({ steps: [{ of: "director", needed: 1 }] }), [{ of: "director", needed: 1 }]);
  const roles = ["director", "shareholder"];
  // A rule counted by one number starts from that number, of the role that holds the power.
  assert.deepEqual(withStep([], roles, "director", "more_than_half"), [{ of: "director", needed: "more_than_half" }, { of: "shareholder", needed: 1 }]);
  // Nothing to start from where the number is not one role's.
  assert.deepEqual(withStep([], roles, undefined, 1), []);
  // No role is in two steps: with every role in a step, nothing is added.
  const both = [{ of: "director", needed: 1 }, { of: "shareholder", needed: "all" }];
  assert.deepEqual(withStep(both, roles, undefined, undefined), both);
  assert.deepEqual(withStep(both, [...roles, "observer"], undefined, undefined)[2], { of: "observer", needed: 1 });
});

test("a rule's row has a label, and a team known by its sentences shows the first rules first", () => {
  assert.equal(ruleLabel("needed.sign"), "Signing for the team");
  assert.equal(ruleLabel("role.board_member"), "Board member");
  assert.equal(ruleLabel("ends.needed.remove_member"), "Until a day");
  assert.equal(ruleLabel("something.new"), "");
  const all = [
    { id: "title", says: "The team is called \u201cShed\u201d." },
    { id: "objection", says: "A change is made as soon as enough have signed it." },
    { id: "run", says: "Everyone in the team runs it together." },
  ];
  const { facts, rest } = firstRules(all);
  assert.deepEqual(facts.map((fact) => [fact.id, fact.label]), [["run", "Who runs it"], ["objection", "Before a change"]]);
  assert.equal(facts[0].short, "Everyone in the team runs it together.");
  assert.deepEqual(rest.map((one) => one.id), ["title"]);
});

test("how many hold a role is two numbers, empty for none, sent with the day", () => {
  assert.deepEqual(holdersOf({ at_least: 2, at_most: null }), ["2", ""]);
  assert.deepEqual(holdersOf("no_end"), ["", ""]);
  assert.deepEqual(roleAnswer("", "", ""), { until: null, at_least: null, at_most: null });
  assert.deepEqual(roleAnswer("2027-06-30", "2", " 5 "), { until: "2027-06-30", at_least: 2, at_most: 5 });
  for (const [least, most] of [["5", "2"], ["0", ""], ["", "501"], ["two", ""], ["1.5", ""]])
    assert.equal(roleAnswer("", least, most), null, `${least}/${most}`);
  assert.equal(shortLine({ role: "owner", more: 1 }), "The role owner needs 1 more person.");
  assert.equal(shortLine({ role: "director", more: 2 }), "The role director needs 2 more people.");
});

test("an emailed invite says the role, the last day when there is one, and that it is not opened", () => {
  const one = { code: "c", email: "dana@acme.example", roles: ["member"], until: null };
  assert.equal(emailedLine(one), "Invited by email as member. They have not opened it yet.");
  assert.equal(emailedLine({ ...one, until: Date.UTC(2027, 6, 1) - 1 }), "Invited by email as member until June 30, 2027. They have not opened it yet.");
});

test("how long things last: the words of minutes, the choices of a secret's yes, and where each rule stands", () => {
  assert.deepEqual([0, 1, 15, 60, 480, 1440].map((minutes) => minutesWords(minutes)), ["0 minutes", "1 minute", "15 minutes", "an hour", "8 hours", "24 hours"]);
  assert.deepEqual(secretYesChoices(60).map(([key]) => key), ["0", "15", "60", "480", "1440"]);
  assert.equal(secretYesChoices(60)[0][1], "Each time");
  assert.equal(secretYesChoices(60)[2][1], "Once, and then not for an hour");
  // What the team has now is a choice even where it is none of the usual ones.
  assert.deepEqual(secretYesChoices(30).map(([key]) => key), ["0", "15", "30", "60", "480", "1440"]);
  const groups = ruleGroups(["lengths.ai_days", "lengths.join_link_days", "lengths.secret_yes_minutes"].map((id) => ({ id })));
  assert.deepEqual(groups.map((group) => [group.heading, group.sentences.length]), [["Deciding", 1], ["AIs and apps", 2]]);
  for (const id of ["join_link_days", "join_ask_days", "ai_days", "remind_days", "secret_yes_minutes"]) assert.notEqual(ruleLabel(`lengths.${id}`), "");
});

test("someone is reminded as many days before as the team's agreement says", () => {
  const day = 24 * 60 * 60 * 1000;
  const team = (remind_days: number) => ({ ended: false, i_may: ["change_agreement"], remind_days, ends: [{ rule: "objection", at: 20 * day, says: "x" }] });
  assert.equal(endsSoon(team(14), 0).length, 0);
  assert.equal(endsSoon(team(30), 0).length, 1);
});

test("a role's answer carries what it can do, and its name only where that changes", () => {
  assert.deepEqual(roleEdit("night_watch", "", "", "", "Night watch", ["read"]), { until: null, at_least: null, at_most: null, may: ["read"] });
  assert.deepEqual(roleEdit("night_watch", "", "1", "", " Officer ", ["read", "sign"]), { until: null, at_least: 1, at_most: null, name: "Officer", may: ["read", "sign"] });
  assert.deepEqual(roleEdit("night_", "", "", "", "Night ", ["read"]), { until: null, at_least: null, at_most: null, may: ["read"] });
  assert.equal(roleEdit("night_watch", "", "x", "", "Officer", []), null);
  assert.equal(roleEdit("night_watch", "", "", "", "  ", []), null);
  assert.equal(newRole(" ", ["read"]), null);
  assert.deepEqual(newRole(" Clerk ", ["read"]), { name: "Clerk", may: ["read"] });
});

test("who can be a member is the team's words, with the months until it looks again", () => {
  assert.equal(whoAnswer("  ", "12"), "none");
  assert.deepEqual(whoAnswer(" People who work here ", ""), { says: "People who work here", again_every_months: null });
  assert.deepEqual(whoAnswer("Bakers", "12"), { says: "Bakers", again_every_months: 12 });
  assert.equal(whoAnswer("Bakers", "a year"), null);
  const said = { id: "who_can_be", says: "Who can be a member: \u201cBakers\u201d." };
  assert.equal(besideLabel(said), "\u201cBakers\u201d.");
  // First on a link's page where the team says it, and not where it does not.
  assert.deepEqual(firstRules([{ id: "run", says: "x" }, said]).facts.map((fact) => fact.id), ["run", "who_can_be"]);
  const unsaid = { id: "who_can_be", says: "This agreement does not say who can be a member." };
  assert.deepEqual(firstRules([{ id: "run", says: "x" }, unsaid]).facts.map((fact) => fact.id), ["run"]);
  assert.equal(besideLabel(unsaid), unsaid.says);
});
