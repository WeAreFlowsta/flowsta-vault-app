import assert from "node:assert/strict";
import { test } from "node:test";
import { allHaveIt, exportFailed, exportSaid, holding, howFar, importFailed, importSaid, keptWords, lastExported, namesInLine, savedRows, savesInOrder, saveWords, type BackupMeta, type ImportResult } from "./your-data";

const NOW = new Date(2026, 11, 30, 15).getTime();
const secs = (year: number, month: number, day: number, hour = 0, minute = 0) => new Date(year, month, day, hour, minute).getTime() / 1000;
const save = (label: string | null, at: number, over: Partial<BackupMeta> = {}): BackupMeta => ({ client_id: "a", app_name: "A", label, created_at: at, data_size: 310 * 1024, content_type: "", ...over });
const result = (over: Partial<ImportResult> = {}): ImportResult => ({ sealed_restored: 0, sealed_skipped: 0, backups_restored: 0, backups_skipped: 0, backups_failed: 0, backups_unsupported: 0, first_failure: null, ...over });

test("the band says where the data is, and warns when it is in one place", () => {
  assert.equal(keptWords(1).title, "Kept only on this device");
  assert.match(keptWords(1).says, /not all of this/);
  assert.equal(keptWords(3).title, "Kept on your 3 devices");
  assert.equal(holding([{ state: "this_device" }, { state: "up_to_date" }, { state: "last_synced" }, { state: "setting_up" }, { state: "removed" }]), 3);
  assert.equal(holding([]), 1);
  assert.deepEqual([namesInLine(["A"]), namesInLine(["A", "B", "C"]), namesInLine(["A", "B", "C", "D"])], ["A", "A, B and C", "A, B and 2 more"]);
  assert.equal(allHaveIt([{ state: "this_device" }, { state: "up_to_date" }, { state: "removed" }]), "all");
  for (const state of ["last_synced", "not_seen_since", "needs_update"]) assert.equal(allHaveIt([{ state: "this_device" }, { state }]), "behind", state);
  assert.equal(allHaveIt([{ state: "this_device_setting_up" }, { state: "up_to_date" }]), "arriving");
  assert.match(keptWords(2, "all").says, /^Each has the same data/);
  assert.match(keptWords(2, "behind").says, /^Not all of them have the newest yet/);
  assert.equal(keptWords(2, "arriving").title, "Still arriving on this device");
  assert.equal(keptWords(null).title, "Kept on your devices", "not known yet is never said as one device");
});

test("the date of the last export", () => {
  assert.equal(lastExported(null, NOW), "Never exported");
  assert.equal(lastExported(secs(2026, 11, 30, 9), NOW), "Last exported today");
  assert.match(lastExported(secs(2026, 10, 30), NOW), /^Last exported on .*30/);
});

test("each app is a row; a copy from another device names it, and a moved account is no app", () => {
  const app = (over = {}) => ({ client_id: "polls", app_name: "ProofPoll", backup_count: 3, total_size: 1, last_backup_at: secs(2026, 11, 30, 9), ...over });
  const rows = savedRows(
    [app({ latest_summary: { counts_by_entry_type: { Poll: 12, Vote: 1 }, total_records: 13 } }), app({ client_id: "ai", app_name: "Your Own AI", has_manifest: true, conversation_count: 48 }), app({ client_id: "n", app_name: "Field Notes", from_device: "x" }), app({ client_id: "n", app_name: "Field Notes", from_device: "gone" }), app({ client_id: "flowsta" }), app({ client_id: "plain" })],
    { x: "Office desktop" },
    NOW,
  );
  assert.deepEqual(rows.map((r) => r.line), ["12 polls and 1 vote · saved today", "48 conversations · saved today", "Made on Office desktop · saved today", "Made on another device · saved today", "From flowsta.com, today", "3 saves · saved today"]);
  assert.equal(new Set(rows.map((r) => r.key)).size, rows.length);
  assert.equal(rows[4].name, "Your account, as it arrived");
});

test("saves: what is not a conversation first, then the newest, each named for what it is", () => {
  const list = savesInOrder([save("conv-0a1b", secs(2026, 11, 28)), save("conv-0a1c.p1", secs(2026, 11, 29)), save("manifest", secs(2026, 11, 27)), save(null, secs(2026, 11, 30, 9, 40))]);
  assert.deepEqual(list.map((s) => saveWords(s, NOW).title.replace(/\u202f/g, " ")), ["Today, 9:40 AM", "Settings and memory", "Conversation, part 2", "Conversation"]);
  assert.equal(saveWords(list[0], NOW).line, "310 KB");
  assert.equal(saveWords(save("backup-1798610557", secs(2026, 11, 30)), NOW).line, "310 KB");
  assert.equal(saveWords(save("before-update", secs(2026, 11, 30)), NOW).line, "“before update” · 310 KB");
});

test("an import says how it ended, and nothing found is never all done", () => {
  assert.deepEqual(importSaid(result({ sealed_restored: 2, backups_restored: 1, sealed_skipped: 14 })), { tone: "ok", title: "3 things came back. 14 were already here.", more: undefined });
  assert.equal(importSaid(result()).title, "That file has nothing to bring back");
  assert.equal(importSaid(result()).tone, "info");
  assert.match(importSaid(result({ backups_skipped: 2 })).more!, /Replace what your apps saved here/);
  const failed = importSaid(result({ backups_failed: 1, backups_restored: 4, first_failure: "no space" }));
  assert.equal(failed.tone, "warn");
  assert.match(failed.more!, /4 things came back.*no space/);
  assert.equal(importSaid(result({ email_status: "restored" })).tone, "ok");
  assert.match(importSaid(result({ backups_restored: 1, backups_unsupported: 2, email_status: "mismatch" })).more!, /2 saves came from an older export.*no longer the one on your account/);
});

test("why an import did not start, and how far one is", () => {
  assert.equal(importFailed("This export belongs to a different identity (uhCAk…)").title, "That file is from a different identity");
  assert.equal(importFailed("That file is not a valid Flowsta export").tone, "bad");
  assert.match(importFailed("Disk full").more!, /Try again.*Disk full$/);
  assert.match(exportFailed("Disk full").more!, /still here.*Try again.*Disk full$/);
  assert.equal(howFar({ op: "export", stage: "", current: 1, total: 4, can_skip: false }), 25);
  assert.equal(howFar({ op: "export", stage: "", current: null, total: null, can_skip: true }), null);
  assert.equal(exportSaid(1, true, false).tone, "warn", "a file without the private records is never said to be everything");
  assert.deepEqual([exportSaid(1, true, true, 2).tone, exportSaid(1, true, true, 2).title], ["warn", "Exported without 2 saves of your apps"]);
  assert.match(exportSaid(4_400_000, false).more!, /signatures are not in it/);
});
