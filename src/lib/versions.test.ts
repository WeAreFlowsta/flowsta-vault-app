import assert from "node:assert/strict";
import { test } from "node:test";
import type { Json } from "./agreements";
import { whatChanged } from "./versions";

const ME = "did:flowsta:uhCAkAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const DANA = "did:flowsta:uhCAkBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";

const first = (): { [member: string]: Json } => ({
  format: "flowsta.agreement.v1",
  title: "Freelance web design",
  made_by: ME,
  made_at: "2027-01-05T09:00:00Z",
  blocks: [
    { block: "parties", roles: { client: [ME], contractor: [DANA] } },
    { block: "clause", heading: "The work", text: "Dana delivers the site design." },
    { block: "clause", text: "Paid on delivery." },
    { block: "review", every_days: 90 },
  ],
});

test("the same document, sent again by someone else, has no changes", () => {
  const again = { ...first(), made_by: DANA, made_at: "2027-02-01T09:00:00Z", replaces: "a".repeat(64) };
  assert.deepEqual(whatChanged(first(), again), []);
});

test("each change is one line, in the builder's words", () => {
  const next = first();
  next.title = "Freelance web design, phase two";
  const blocks = next.blocks as { [member: string]: Json }[];
  blocks[1] = { block: "clause", heading: "The work", text: "Dana delivers it in three stages." };
  blocks[3] = { block: "review", every_days: 30 };
  blocks.push({ block: "ending", who: ["client"], notice_days: 14 });
  assert.deepEqual(whatChanged(first(), next), ['The title was "Freelance web design".', "Changed: Words: The work.", "Changed: A review.", "Added: Ending it."]);
});

test("a section taken out, a person changed, and how public", () => {
  const next = first();
  const blocks = next.blocks as { [member: string]: Json }[];
  blocks[0] = { block: "parties", roles: { client: [ME], contractor: [{ open: "A designer" }] } };
  blocks.splice(2, 1);
  next.public = "none";
  assert.deepEqual(whatChanged(first(), next), ["Who is agreeing changed.", "How public it is changed.", "Removed: Words."]);
});

test("the same sections in another order say so", () => {
  const next = first();
  const blocks = next.blocks as { [member: string]: Json }[];
  [blocks[2], blocks[3]] = [blocks[3], blocks[2]];
  assert.deepEqual(whatChanged(first(), next), ["The sections are in a different order."]);
});
