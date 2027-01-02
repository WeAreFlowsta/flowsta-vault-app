#!/usr/bin/env node
/**
 * Headless operation matrix for the Vault bridge.
 *
 * Drives sign / amend / revoke / thumbnail / profile through the localhost
 * bridge across the cold-start / locked / denied / double-submit conditions,
 * using the job model end to end. Requires a DEBUG vault started with
 * FLOWSTA_VAULT_AUTO_APPROVE=1 (approval dialogs resolve headlessly; the
 * /dev/lock + /dev/unlock endpoints and the x-flowsta-test-deny header are
 * active only then).
 *
 * Usage:
 *   node scripts/bridge-matrix.mjs --phase=refusal   # quota-refusal leg only
 *   node scripts/bridge-matrix.mjs --phase=backup    # third-party /backup leg
 *   node scripts/bridge-matrix.mjs --phase=password  # change → relock → unlock with the new one → ready
 *   node scripts/bridge-matrix.mjs --phase=grants    # email never leaks without a grant; scopes ride /authenticate
 *   node scripts/bridge-matrix.mjs --phase=full      # everything else
 *   node scripts/bridge-matrix.mjs --phase=create    # create an identity on a FRESH instance (+ restore twin)
 *   node scripts/bridge-matrix.mjs --phase=v16-before|v16-after  # signing v1.6: write on v1.5 with
 *       the pass held (VAULT_TEST_HOLD_V16=1 on the instance), then the carry and the switch
 *       (scripts/matrix-signing-v16.sh runs both)
 *       needs VAULT_MATRIX_PORT = a fresh test instance (no identity yet), and
 *       optionally VAULT_MATRIX_RESTORE_PORT = a second fresh instance for the twin
 *   node scripts/bridge-matrix.mjs --phase=hardening # who may learn or do what: addressing, callers, shared origins, link tokens, unlink
 *   node scripts/bridge-matrix.mjs --phase=switcher  # 1.5.0: two identities in one Vault, switch, one agent
 *       one identity, the epoch, claims, reset -> restore -> email. Same two fresh instances
 *       as --phase=create (VAULT_MATRIX_PORT required, VAULT_MATRIX_RESTORE_PORT optional).
 *   node scripts/bridge-matrix.mjs --phase=devices   # 1.6.0: one identity on two devices
 *   node scripts/bridge-matrix.mjs --phase=v17-devices # 2.0: one identity on two devices that move to signing
 *       v1.7 at different times; each lists every signature once throughout. Two FRESH instances
 *       started with VAULT_TEST_HOLD_V17=1 (VAULT_TEST_HOLD_V17=1 MATRIX_PHASE=v17-devices scripts/matrix-devices.sh).
 *   node scripts/bridge-matrix.mjs --phase=agreement # 2.0: two throwaway staging identities send, sign, decline,
 *       withdraw, block, link, save and prove agreements through the real mailbox, and reach the end of
 *       the month's signatures (MATRIX_PHASE=agreement scripts/matrix-devices.sh). It calls the staging
 *       test door nine times, and the door takes 10 calls in 15 minutes: leave 15 minutes between runs.
 *   node scripts/bridge-matrix.mjs --phase=solo      # 2.0: a team started with a name alone, then an invite,
 *       between two fresh instances (MATRIX_PHASE=solo scripts/matrix-devices.sh).
 *   node scripts/bridge-matrix.mjs --phase=blocks    # 2.0: agreements as the builder writes them, between two
 *       throwaway staging identities: every block at once, promises, comments, what is new, a name asked
 *       for, definitions, signing for a company, an attached file, endings, a change
 *       (MATRIX_PHASE=blocks scripts/matrix-devices.sh). It calls the staging test door twice.
 *   node scripts/bridge-matrix.mjs --phase=stage     # 2.0: a team whose agreement says what changes later; the
 *       owner changes the agreement twice (the second takes every person's signature), then confirms the step and
 *       both Vaults read the later rules in force (MATRIX_PHASE=stage scripts/matrix-devices.sh).
 *   node scripts/bridge-matrix.mjs --phase=later     # 2.0: a team's page of blocks with two steps that come later:
 *       one waits for people and is confirmed by one Vault, one is asked about and then signed
 *       (MATRIX_PHASE=later scripts/matrix-devices.sh).
 *   node scripts/bridge-matrix.mjs --phase=tool      # 2.0: the flowsta tool as two programs at one Vault, a team's secret
 *       looked for in a commit, and one handed to a program (FLOWSTA_TOOL=<the tool> MATRIX_PHASE=tool scripts/matrix-devices.sh).
 *   node scripts/bridge-matrix.mjs --phase=keeper    # 2.0: a computer that keeps copies for a team: it joins the
 *       team's home from its seed alone and can open nothing (MATRIX_PHASE=keeper scripts/matrix-devices.sh).
 *   node scripts/bridge-matrix.mjs --phase=members   # 2.0: a suspension the team's rules refuse says why at once,
 *       the team sets notice before a removal, and a removal then waits with its reason (MATRIX_PHASE=members scripts/matrix-devices.sh).
 *   node scripts/bridge-matrix.mjs --phase=pause     # 2.0: a member who cannot pause a tool asks the owner, who sees
 *       the ask and pauses (MATRIX_PHASE=pause scripts/matrix-devices.sh).
 *   node scripts/bridge-matrix.mjs --phase=username  # 2.0: a throwaway staging identity takes a username and a
 *       second finds it, from Flowsta and from the identity network alone. Two FRESH instances as for devices
 *       (MATRIX_PHASE=username scripts/matrix-devices.sh).
 *   node scripts/bridge-matrix.mjs --phase=restart   # a synced device restarts, then a record crosses each way, timed
 *   node scripts/bridge-matrix.mjs --phase=readd     # a device removed and added back by the phrase ten times, each timed
 *       (MATRIX_PHASE=readd scripts/matrix-devices.sh runs it on two fresh instances)
 *   node scripts/bridge-matrix.mjs --phase=maker-off-before|maker-off-after  # a device joins while the
 *       device that made the app backups is off (scripts/matrix-maker-off.sh runs both and stops A between)
 *   node scripts/bridge-matrix.mjs --phase=moved-off-before|-during|-after  # one device is given a key of
 *       its own while the identity's other device is off (scripts/matrix-moved-off.sh runs the three)
 *       add with a code, sync, connections, backups, lock-and-sync, remove, stand down, the phrase
 *       door. Two FRESH instances: VAULT_MATRIX_PORT (A) and VAULT_MATRIX_RESTORE_PORT (B).
 *   node scripts/bridge-matrix.mjs --phase=bulk      # 1.7.0: an identity past one gossip batch - A holds
 *       VAULT_MATRIX_BULK_RECORDS (2500) records before B joins; B must hold them all within
 *       VAULT_MATRIX_BULK_WAIT_MIN (45) minutes. Same two FRESH instances as --phase=devices.
 *   node scripts/bridge-matrix.mjs --phase=bulk-move-before|bulk-move-after|bulk-move-retired
 *       1.7.0: two 1.6.1 devices of an N-record identity both move at once - driven by
 *       scripts/matrix-bulk-move.sh
 *   node scripts/bridge-matrix.mjs --phase=webera    # 1.7.0: a migrated identity restored on a FRESH instance,
 *       its web-era signatures and amendments counted from the 0.7 read alone (phrase file, see webEraLeg)
 *   node scripts/bridge-matrix.mjs --phase=move-before|move-after|move-retired|move-update
 *       1.7.0: the move through the app - driven by scripts/matrix-move.sh (1.6.1 build, then this build three times)
 *   node scripts/bridge-matrix.mjs                   # all legs
 *
 * Env:
 *   VAULT_MATRIX_ORIGIN   Flowsta page origin to impersonate
 *                         (default https://ourtest.flowsta.com)
 *   VAULT_MATRIX_NAME     display name used by the profile legs
 *                         (default: keep whatever /status reports)
 *   VAULT_MATRIX_API      API base for quota cross-checks
 *                         (default https://auth-api-staging.flowsta.com)
 *   VAULT_MATRIX_APP_CLIENT_ID
 *                         registered third-party app client_id for the
 *                         backup leg (leg self-skips when unset)
 *   VAULT_MATRIX_PASSWORD the dev vault's CURRENT unlock password, for the
 *                         password leg (leg self-skips when unset; the leg
 *                         changes it and changes it back)
 */

import crypto from "node:crypto";
import fs from "node:fs";

const ORIGIN = process.env.VAULT_MATRIX_ORIGIN || "https://ourtest.flowsta.com";
const EVIL_ORIGIN = "https://example.com";
// A time the nodes give: each writes what it holds once in ten minutes, two
// have to say it, and then each Vault reads it in its own round.
const NODES_TIME_SECS = 1500;
const API =
  process.env.VAULT_MATRIX_API || "https://auth-api-staging.flowsta.com";
const PHASE = (
  process.argv.find((a) => a.startsWith("--phase=")) || "--phase=all"
).split("=")[1];

const TINY_PNG =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
const TINY_PNG_2 =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

let PORT = null;
const results = [];
let failures = 0;

function record(name, ok, detail = "") {
  results.push({ name, ok, detail });
  if (!ok) failures++;
  console.log(
    `${ok ? "  ✓" : "  ✗ FAIL"} ${name}${detail ? ` — ${detail}` : ""}`,
  );
}

function randomHash() {
  return crypto.randomBytes(32).toString("hex");
}

async function api(
  path,
  { method = "GET", body, origin = ORIGIN, deny = false } = {},
) {
  const headers = { "content-type": "application/json" };
  if (origin) headers.origin = origin;
  if (deny) headers["x-flowsta-test-deny"] = "1";
  const resp = await fetch(`http://127.0.0.1:${PORT}${path}`, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await resp.json().catch(() => null);
  return { status: resp.status, data };
}

async function findPort() {
  // VAULT_MATRIX_PORT pins the target - the scan takes the FIRST responding
  // port, which is wrong when an installed vault (27777) and a dev vault
  // (27778) are both running.
  const pinned = Number(process.env.VAULT_MATRIX_PORT || 0);
  const ports = pinned ? [pinned] : [27777, 27778, 27779];
  for (const p of ports) {
    try {
      const resp = await fetch(`http://127.0.0.1:${p}/status`, {
        signal: AbortSignal.timeout(2000),
      });
      if (resp.ok) {
        PORT = p;
        return resp.json();
      }
    } catch {}
  }
  throw new Error(
    "Vault bridge not reachable on 27777-27779. Is the vault running?",
  );
}

async function submitJob(path, body, opts = {}) {
  const { status, data } = await api(path, {
    method: "POST",
    body: { ...body, job: true },
    ...opts,
  });
  if (status !== 200 || !data?.job_id) {
    throw new Error(
      `job submit ${path} failed: ${status} ${JSON.stringify(data)}`,
    );
  }
  return data.job_id;
}

/** Poll a job to completion. Returns { stages, final } where final is the
 * last snapshot (stage done or failed). */
async function pollJob(
  jobId,
  { timeoutMs = 15 * 60 * 1000, intervalMs = 750 } = {},
) {
  const stages = [];
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const { status, data } = await api(`/op-status/${jobId}`);
    if (status === 404) throw new Error(`job ${jobId} expired/unknown`);
    if (data?.stage && data.stage !== stages[stages.length - 1])
      stages.push(data.stage);
    if (data?.stage === "done" || data?.stage === "failed")
      return { stages, final: data };
    await new Promise((r) => setTimeout(r, intervalMs));
  }
  throw new Error(
    `job ${jobId} did not finish within ${timeoutMs / 1000}s (stages: ${stages})`,
  );
}

async function runJob(path, body, opts = {}) {
  const jobId = await submitJob(path, body, opts);
  return { jobId, ...(await pollJob(jobId, opts)) };
}

/** Fetch /signatures with retries (right after a cold start the conductor
 * needs a few seconds). */
async function getSignatures({ attempts = 20, delayMs = 3000 } = {}) {
  let last;
  for (let i = 0; i < attempts; i++) {
    last = await api("/signatures");
    if (last.status === 200) return last.data.signatures;
    await new Promise((r) => setTimeout(r, delayMs));
  }
  throw new Error(
    `/signatures unavailable: ${last.status} ${JSON.stringify(last.data)}`,
  );
}

async function findRecord(fileHash, { attempts = 10, delayMs = 1000 } = {}) {
  for (let i = 0; i < attempts; i++) {
    const sigs = await getSignatures();
    const hits = sigs.filter((s) => s.file_hash === fileHash);
    if (hits.length > 0) return { hits, all: sigs };
    await new Promise((r) => setTimeout(r, delayMs));
  }
  return { hits: [], all: await getSignatures() };
}

async function serverQuota(agentKey) {
  try {
    const resp = await fetch(
      `${API}/api/v1/sign-it/quota/by-agent?agent_pub_key=${encodeURIComponent(agentKey)}`,
      { signal: AbortSignal.timeout(10000) },
    );
    if (!resp.ok) return null;
    return resp.json();
  } catch {
    return null;
  }
}

function signBody(fileHash, extra = {}) {
  return {
    file_hash: fileHash,
    label: "bridge-matrix.txt",
    app_name: "Bridge matrix",
    comment: "automated bridge matrix run",
    thumbnail: TINY_PNG,
    commit: true,
    ...extra,
  };
}

// ───────────────────────── legs ─────────────────────────

async function preflight() {
  console.log("\n── Preflight");
  const status = await findPort();
  record("bridge reachable", true, `port ${PORT}`);
  record("vault unlocked", status.unlocked === true);
  if (!status.unlocked) throw new Error("Unlock the vault first, then re-run.");

  // Dev endpoints active = the auto-approve flag is actually on.
  // GET /dev/status is nondestructive (a POST probe once re-unlocked a live
  // vault and respawned the conductor mid-run).
  const devProbe = await api("/dev/status");
  const devActive = devProbe.status === 200 && devProbe.data?.harness === true;
  record(
    "dev harness endpoints active (auto-approve flag on)",
    devActive,
    devActive
      ? ""
      : `got ${devProbe.status} — start the vault with FLOWSTA_VAULT_AUTO_APPROVE=1`,
  );
  if (!devActive) throw new Error("auto-approve flag missing");

  const sigs = await getSignatures();
  record(
    "GET /signatures (flowsta origin)",
    Array.isArray(sigs),
    `${sigs.length} records`,
  );

  const evil = await api("/signatures", { origin: EVIL_ORIGIN });
  record(
    "GET /signatures refused for non-Flowsta origin",
    evil.status === 403 && evil.data?.error === "tier_forbidden",
  );

  const noOrigin = await api("/signatures", { origin: null });
  record("GET /signatures refused without origin", noOrigin.status === 403);

  return { status, baseline: sigs };
}

async function guardLegs() {
  console.log("\n── Guards");
  const evilCommit = await api("/sign-document", {
    method: "POST",
    body: signBody(randomHash()),
    origin: EVIL_ORIGIN,
  });
  record(
    "commit refused for non-Flowsta origin",
    evilCommit.status === 403 && evilCommit.data?.error === "tier_forbidden",
  );

  const badHash = await api("/sign-document", {
    method: "POST",
    body: signBody("nothex"),
  });
  record(
    "invalid file_hash refused",
    badHash.status === 400 && badHash.data?.error === "invalid_file_hash",
  );

  const reserved = Buffer.from(
    "flowsta-auth-challenge:v1:xx1234",
    "ascii",
  ).toString("hex");
  const reservedResp = await api("/sign-document", {
    method: "POST",
    body: signBody(reserved),
  });
  record(
    "reserved-prefix hash refused",
    reservedResp.status === 403 &&
      reservedResp.data?.error === "reserved_prefix",
  );

  const unknownJob = await api("/op-status/sign-0-deadbeef");
  record("unknown job id → 404", unknownJob.status === 404);

  const badSupersedes = await api("/sign-document", {
    method: "POST",
    body: signBody(randomHash(), { supersedes: "zz" }),
  });
  record("invalid supersedes refused", badSupersedes.status === 400);

  // /authenticate reserved-prefix carve-out. This endpoint IS the web
  // vault-grant login, so it must sign the `flowsta-auth-challenge:v1:`
  // string - but ONLY for a first-party origin, and no other reserved
  // prefix, ever. (A 2026-07-09 hardening blanket-refused all of them and
  // silently broke Chromium desktop login until 2026-08-02.)
  const b64 = (s) => Buffer.from(s, "utf8").toString("base64");
  const loginFromFlowsta = await api("/authenticate", {
    method: "POST",
    origin: ORIGIN,
    body: {
      app_name: "Flowsta",
      challenge: b64("flowsta-auth-challenge:v1:matrixnonce:flowsta"),
      reason: "matrix login",
    },
  });
  record(
    "login challenge signs from a Flowsta origin",
    loginFromFlowsta.status === 200 && !!loginFromFlowsta.data?.signature,
    `${loginFromFlowsta.status} ${loginFromFlowsta.data?.error || ""}`,
  );

  const loginFromEvil = await api("/authenticate", {
    method: "POST",
    origin: EVIL_ORIGIN,
    body: {
      app_name: "Evil",
      challenge: b64("flowsta-auth-challenge:v1:matrixnonce:flowsta"),
      reason: "matrix login",
    },
  });
  record(
    "login challenge refused from a non-Flowsta origin",
    loginFromEvil.status === 400 &&
      loginFromEvil.data?.error === "reserved_prefix",
    `${loginFromEvil.status} ${loginFromEvil.data?.error || ""}`,
  );

  const relayFromFlowsta = await api("/authenticate", {
    method: "POST",
    origin: ORIGIN,
    body: {
      app_name: "Flowsta",
      challenge: b64("flowsta-relay-login:v1:matrixnonce"),
      reason: "matrix relay",
    },
  });
  record(
    "other reserved prefixes refused even from Flowsta",
    relayFromFlowsta.status === 400 &&
      relayFromFlowsta.data?.error === "reserved_prefix",
    `${relayFromFlowsta.status} ${relayFromFlowsta.data?.error || ""}`,
  );
}

async function quotaRefusalLeg(agentKey) {
  console.log("\n── Quota refusal (expects the account at/over its limit)");
  const before = await serverQuota(agentKey);
  if (before)
    console.log(
      `  server quota: ${before.used}/${before.limit} (${before.tier})`,
    );
  if (before && before.used < before.limit) {
    record(
      `quota refusal skipped - account not exhausted (${before.used}/${before.limit} ${before.tier}); run --phase=refusal on an at-limit account to exercise it`,
      true,
    );
    return;
  }
  const { stages, final } = await runJob(
    "/sign-document",
    signBody(randomHash()),
  );
  record(
    "sign at exhausted quota fails",
    final.stage === "failed",
    JSON.stringify(final),
  );
  record(
    "…with quota_exceeded",
    final.error === "quota_exceeded",
    final.error || "",
  );
  record(
    "…refused BEFORE the approval dialog",
    !stages.includes("awaiting_approval"),
    `stages: ${stages}`,
  );
}

async function happyRow(profileName) {
  console.log("\n── Happy row (one of each op)");
  const hashA = randomHash();

  const sign = await runJob("/sign-document", signBody(hashA));
  record(
    "sign publishes",
    sign.final.stage === "done" && !!sign.final.result?.action_hash,
    JSON.stringify(sign.final).slice(0, 200),
  );
  // Stages may be too brief to OBSERVE (fast pipeline vs 750ms polls) —
  // truthfulness means every stage we did see is a known stage in pipeline
  // order, ending at done.
  const PIPELINE = [
    "waiting_unlock",
    "preparing",
    "awaiting_approval",
    "publishing",
    "done",
  ];
  const idxs = sign.stages.map((st) => PIPELINE.indexOf(st));
  const ordered = idxs.every((v, i) => v >= 0 && (i === 0 || v >= idxs[i - 1]));
  record(
    "sign stages truthful",
    ordered && sign.stages[sign.stages.length - 1] === "done",
    `stages: ${sign.stages}`,
  );
  const recA = await findRecord(hashA);
  record(
    "signature visible in Vault-first read within seconds",
    recA.hits.length === 1,
  );
  // The thumbnail rides BEHIND the publish (background task) — poll for it.
  let thumbSeen = false;
  for (let i = 0; i < 30 && !thumbSeen; i++) {
    const check = await findRecord(hashA, { attempts: 1 });
    thumbSeen = !!check.hits[0]?.thumbnail;
    if (!thumbSeen) await new Promise((r) => setTimeout(r, 3000));
  }
  record("…thumbnail lands shortly after (background ride)", thumbSeen);
  const aHash = sign.final.result?.action_hash;

  const amend = await runJob(
    "/sign-document",
    signBody(hashA, {
      supersedes: aHash,
      thumbnail: TINY_PNG_2,
      comment: "amended by matrix",
    }),
  );
  record(
    "amend publishes",
    amend.final.stage === "done" && !!amend.final.result?.action_hash,
    JSON.stringify(amend.final).slice(0, 200),
  );
  const bHash = amend.final.result?.action_hash;
  const recAfterAmend = await findRecord(hashA);
  const recB = recAfterAmend.hits.find((s) => s.action_hash === bHash);
  record(
    "amend record carries supersedes marker",
    recB?.supersedes === aHash,
    `got ${recB?.supersedes}`,
  );

  const thumb = await runJob("/set-thumbnail", {
    action_hash: bHash,
    thumbnail: TINY_PNG,
  });
  record(
    "thumbnail publishes",
    thumb.final.stage === "done" && !!thumb.final.result?.thumbnail_hash,
    JSON.stringify(thumb.final).slice(0, 200),
  );

  const revoke = await runJob("/revoke-signature", {
    action_hash: aHash,
    reason: "matrix: superseded original",
  });
  record(
    "revoke publishes",
    revoke.final.stage === "done" && !!revoke.final.result?.revocation_hash,
    JSON.stringify(revoke.final).slice(0, 200),
  );
  const recAfterRevoke = await findRecord(hashA);
  const revokedA = recAfterRevoke.hits.find((s) => s.action_hash === aHash);
  record("revocation visible in Vault-first read", revokedA?.revoked === true);
  // What anyone who checks the file is told, read by Flowsta's server from
  // the public network: withdrawn, with when and why.
  let told = null;
  for (let i = 0; i < 30 && !told?.revoked; i++) {
    if (i > 0) await new Promise((r) => setTimeout(r, 10_000));
    const answer = await fetch(
      `${API}/api/v1/sign-it/verify?hash=${hashA}`,
    ).catch(() => null);
    if (!answer?.ok) continue;
    const withdrawn = ((await answer.json()).signatures || []).filter(
      (one) => one.revoked,
    );
    if (withdrawn.length === 1) told = withdrawn[0];
  }
  record(
    "the public check says the signature was withdrawn, when and why",
    told?.revoked === true &&
      Math.abs(Date.now() - Number(told.revoked_at)) < 30 * 60_000 &&
      told.revocation_reason === "matrix: superseded original",
    JSON.stringify(told || null).slice(0, 300),
  );

  const profile = await runJob("/profile-update", {
    display_name: profileName,
  });
  record(
    "profile update lands",
    profile.final.stage === "done",
    JSON.stringify(profile.final).slice(0, 200),
  );

  return { hashA, aHash, bHash };
}

async function deniedRow(ctx, profileName) {
  console.log("\n── Denied row");
  const freshHash = randomHash();
  const sign = await runJob("/sign-document", signBody(freshHash), {
    deny: true,
  });
  record(
    "denied sign fails with user_denied",
    sign.final.stage === "failed" && sign.final.error === "user_denied",
    JSON.stringify(sign.final).slice(0, 160),
  );
  const rec = await findRecord(freshHash, { attempts: 2, delayMs: 1000 });
  record("denied sign published NOTHING", rec.hits.length === 0);

  const amend = await runJob(
    "/sign-document",
    signBody(ctx.hashA, { supersedes: ctx.bHash }),
    { deny: true },
  );
  record(
    "denied amend fails with user_denied",
    amend.final.stage === "failed" && amend.final.error === "user_denied",
  );

  const revoke = await runJob(
    "/revoke-signature",
    { action_hash: ctx.bHash, reason: "matrix denied" },
    { deny: true },
  );
  record(
    "denied revoke fails with user_denied",
    revoke.final.stage === "failed" && revoke.final.error === "user_denied",
  );
  const recB = await findRecord(ctx.hashA, { attempts: 1 });
  record(
    "denied revoke changed nothing",
    recB.hits.find((s) => s.action_hash === ctx.bHash)?.revoked !== true,
  );

  const thumb = await runJob(
    "/set-thumbnail",
    { action_hash: ctx.bHash, thumbnail: TINY_PNG_2 },
    { deny: true },
  );
  record(
    "denied thumbnail fails with user_denied",
    thumb.final.stage === "failed" && thumb.final.error === "user_denied",
  );

  const profile = await runJob(
    "/profile-update",
    { display_name: `${profileName} DENIED` },
    { deny: true },
  );
  record(
    "denied profile fails with user_denied",
    profile.final.stage === "failed" && profile.final.error === "user_denied",
  );
}

async function doubleSubmitRow(profileName) {
  console.log("\n── Double-submit row");
  const hashC = randomHash();
  const body = signBody(hashC);
  const [id1, id2] = await Promise.all([
    submitJob("/sign-document", body),
    submitJob("/sign-document", body),
  ]);
  record(
    "double sign submit coalesces to one job",
    id1 === id2,
    `${id1} vs ${id2}`,
  );
  const done = await pollJob(id1);
  record(
    "coalesced sign completes",
    done.final.stage === "done" && !!done.final.result?.action_hash,
  );
  const rec = await findRecord(hashC);
  record(
    "exactly ONE record published for double submit",
    rec.hits.length === 1,
    `${rec.hits.length} records`,
  );
  const cHash = done.final.result?.action_hash;

  const [t1, t2] = await Promise.all([
    submitJob("/set-thumbnail", { action_hash: cHash, thumbnail: TINY_PNG_2 }),
    submitJob("/set-thumbnail", { action_hash: cHash, thumbnail: TINY_PNG_2 }),
  ]);
  record("double thumbnail coalesces", t1 === t2);
  const tDone = await pollJob(t1);
  record("coalesced thumbnail completes", tDone.final.stage === "done");

  const [r1, r2] = await Promise.all([
    submitJob("/revoke-signature", {
      action_hash: cHash,
      reason: "matrix double revoke",
    }),
    submitJob("/revoke-signature", {
      action_hash: cHash,
      reason: "matrix double revoke",
    }),
  ]);
  record("double revoke coalesces", r1 === r2);
  const rDone = await pollJob(r1);
  record("coalesced revoke completes", rDone.final.stage === "done");

  const [p1, p2] = await Promise.all([
    submitJob("/profile-update", { display_name: profileName }),
    submitJob("/profile-update", { display_name: profileName }),
  ]);
  record("double profile coalesces", p1 === p2);
  const pDone = await pollJob(p1);
  record("coalesced profile completes", pDone.final.stage === "done");

  return { hashC, cHash };
}

async function lockedRow(ctx, profileName) {
  console.log("\n── Locked row (submit while locked, then unlock)");
  const lock = await api("/dev/lock", { method: "POST", body: {} });
  record("/dev/lock", lock.status === 200, JSON.stringify(lock.data));

  const st = await api("/status");
  record("status reports locked", st.data?.unlocked === false);
  const readLocked = await api("/signatures");
  record(
    "locked read refuses without popping unlock",
    readLocked.status === 403 && readLocked.data?.error === "vault_locked",
  );

  const hashE = randomHash();
  const jobs = {
    sign: await submitJob("/sign-document", signBody(hashE)),
    thumbnail: await submitJob("/set-thumbnail", {
      action_hash: ctx.bHash,
      thumbnail: TINY_PNG,
    }),
    revoke: await submitJob("/revoke-signature", {
      action_hash: ctx.bHash,
      reason: "matrix: locked-row revoke",
    }),
    profile: await submitJob("/profile-update", { display_name: profileName }),
  };

  // Every job should truthfully report waiting_unlock while locked.
  await new Promise((r) => setTimeout(r, 2500));
  for (const [op, id] of Object.entries(jobs)) {
    const snap = await api(`/op-status/${id}`);
    record(
      `${op} job reports waiting_unlock while locked`,
      snap.data?.stage === "waiting_unlock",
      `stage: ${snap.data?.stage}`,
    );
  }

  // Login challenge arriving while LOCKED is HELD through the unlock (the
  // sign-in page's zero-click promise): /authenticate must not answer
  // vault_locked straight away - it raises the unlock screen, waits, and
  // carries the same request into approval once unlocked.
  const b64 = (s) => Buffer.from(s, "utf8").toString("base64");
  let heldSettled = false;
  const heldLogin = api("/authenticate", {
    method: "POST",
    origin: ORIGIN,
    body: {
      app_name: "Flowsta",
      challenge: b64("flowsta-auth-challenge:v1:matrixheld:flowsta"),
      reason: "matrix: held through unlock",
    },
  }).then((r) => {
    heldSettled = true;
    return r;
  });
  await new Promise((r) => setTimeout(r, 2500));
  record(
    "login challenge is HELD while locked (no immediate vault_locked)",
    !heldSettled,
  );

  const unlock = await api("/dev/unlock", { method: "POST", body: {} });
  record(
    "/dev/unlock",
    unlock.status === 200,
    JSON.stringify(unlock.data).slice(0, 120),
  );

  const heldResult = await heldLogin;
  record(
    "held login challenge signs after unlock",
    heldResult.status === 200 && !!heldResult.data?.signature,
    `${heldResult.status} ${heldResult.data?.error || ""}`,
  );

  for (const [op, id] of Object.entries(jobs)) {
    const done = await pollJob(id);
    record(
      `${op} job rides through unlock to done`,
      done.final.stage === "done",
      `${JSON.stringify(done.final).slice(0, 160)} stages: ${done.stages}`,
    );
  }
  const recE = await findRecord(hashE);
  record("locked-row sign visible in Vault-first read", recE.hits.length === 1);
}

async function coldStartRow(ctx, profileName) {
  console.log("\n── Cold-start row (submit immediately after unlock)");
  const lock = await api("/dev/lock", { method: "POST", body: {} });
  record("/dev/lock (cold prep)", lock.status === 200);
  const unlock = await api("/dev/unlock", { method: "POST", body: {} });
  record("/dev/unlock (cold prep)", unlock.status === 200);

  const hashF = randomHash();
  const jobs = {
    sign: await submitJob("/sign-document", signBody(hashF)),
    thumbnail: await submitJob("/set-thumbnail", {
      action_hash: ctx.cHash,
      thumbnail: TINY_PNG,
    }),
    profile: await submitJob("/profile-update", { display_name: profileName }),
  };

  const outcomes = {};
  for (const [op, id] of Object.entries(jobs)) {
    outcomes[op] = await pollJob(id);
    record(
      `${op} cold-start job completes`,
      outcomes[op].final.stage === "done",
      `${JSON.stringify(outcomes[op].final).slice(0, 160)} stages: ${outcomes[op].stages}`,
    );
  }
  record(
    "cold-start jobs saw a preparing stage",
    Object.values(outcomes).some((o) => o.stages.includes("preparing")),
    Object.entries(outcomes)
      .map(([k, o]) => `${k}: ${o.stages}`)
      .join(" | "),
  );
  const recF = await findRecord(hashF);
  record("cold-start sign visible in Vault-first read", recF.hits.length === 1);
}

async function signatureOnlyLeg(baselineCount) {
  console.log("\n── Signature-only (non-Flowsta app, no publish)");
  const h = randomHash();
  const resp = await api("/sign-document", {
    method: "POST",
    body: { file_hash: h, app_name: "Matrix third-party", commit: false },
    origin: EVIL_ORIGIN,
  });
  record(
    "signature-only sign works for any origin",
    resp.status === 200 && !!resp.data?.signature,
  );
  record("…and returns no action_hash", !resp.data?.action_hash);
  const sigs = await getSignatures();
  record("…and published nothing", !sigs.some((s) => s.file_hash === h));
}

// ── Profile sync leg: a bridge write must land in the vault's own state
// (the config mirror the app UI and header chip read), and at rest the
// server's public-profile cache must agree with the vault. The bridge
// itself never pushes the cache — the web dashboard and the in-app editor
// do — so the cache comparison happens only after the baseline restore.
// Picture writes are NOT exercised here: /dev/identity exposes only the
// picture length, so a test could not restore a real avatar it clobbered.
async function profileSyncLeg(trueBaseline) {
  console.log("\n── Profile sync leg");
  const before = await api("/dev/identity");
  record(
    "identity read-back available",
    before.status === 200 && !!before.data,
    JSON.stringify(before.data)?.slice(0, 140),
  );
  if (before.status !== 200) return;
  // Earlier legs rename the vault to profileName — restore to the name
  // the vault held BEFORE the matrix ran, not to their leftovers.
  const original = trueBaseline ?? before.data.display_name;
  const originalPicLen = before.data.profile_picture_len;

  const testName = `Matrix Sync ${Date.now() % 100000}`;
  const set = await runJob("/profile-update", { display_name: testName });
  record("sync: bridge write lands", set.final.stage === "done");
  let ident = await api("/dev/identity");
  record(
    "sync: vault state reflects the write immediately (no reload)",
    ident.data?.display_name === testName,
    `vault now "${ident.data?.display_name}"`,
  );

  const restore = await runJob("/profile-update", { display_name: original });
  record("sync: baseline name restored", restore.final.stage === "done");
  ident = await api("/dev/identity");
  record("sync: vault back to baseline", ident.data?.display_name === original);

  const uname = ident.data?.web_username;
  if (!uname) {
    record("server cache cross-check skipped (no username set)", true);
    return;
  }
  // The cache is an async best-effort projection (vault frontend pushes it
  // after the event lands) - allow it a few seconds to catch up.
  let prof = null;
  let cacheOk = false;
  for (let i = 0; i < 5; i++) {
    const resp = await fetch(
      `${API}/api/v1/profiles/by-username/${encodeURIComponent(uname)}`,
    );
    prof = resp.ok ? (await resp.json().catch(() => null))?.profile : null;
    if (prof?.display_name === original) {
      cacheOk = true;
      break;
    }
    await new Promise((r) => setTimeout(r, 2000));
  }
  record(
    "server profile cache agrees with vault at rest",
    cacheOk,
    `cache "${prof?.display_name}" vs vault "${original}"`,
  );
  record(
    "server cache has an avatar when the vault does",
    prof && (originalPicLen > 0 ? !!prof?.profile_picture : true),
    `vault pic len ${originalPicLen}, cache pic ${prof?.profile_picture ? "present" : "absent"}`,
  );
}

// ───────────────────────── backup leg ─────────────────────────
//
// Exercises the third-party /backup surface (previously ZERO coverage):
// linked-app fixture, write/retrieve round-trip, the error taxonomy
// (404 absent vs non-404 failures - the split write guards depend on),
// per-origin isolation, delete semantics, and an app revoking its own
// link. Needs a client_id registered on the API the vault points at
// (auto-approve resolves the link dialog):
//   VAULT_MATRIX_APP_CLIENT_ID   registered third-party app client_id
const APP_CLIENT_ID = process.env.VAULT_MATRIX_APP_CLIENT_ID || "";
const APP_ORIGIN = "https://backup-matrix.example";

function canonicalPayload(records) {
  return {
    version: 1,
    _summary: { countsByEntryType: { Test: records }, totalRecords: records },
    cells: [],
    app: { name: "Matrix Backup Fixture", client_id: APP_CLIENT_ID },
  };
}

async function backupLegs() {
  console.log("\n── Backups (third-party surface)");
  if (!APP_CLIENT_ID) {
    record(
      "backup leg skipped - set VAULT_MATRIX_APP_CLIENT_ID (a registered app client_id)",
      true,
    );
    return;
  }

  // Fixture: link a synthetic app install under our own origin. The link
  // key must be agent-key-SHAPED (39 bytes with the 0x84 0x20 0x24 prefix,
  // "uhCAk…" once encoded) - the Vault validates the format.
  const linkKeyRaw = crypto.randomBytes(39);
  linkKeyRaw[0] = 0x84;
  linkKeyRaw[1] = 0x20;
  linkKeyRaw[2] = 0x24;
  const linkKey = `u${linkKeyRaw.toString("base64url")}`;
  const link = await api("/link-identity", {
    method: "POST",
    origin: APP_ORIGIN,
    body: {
      app_name: "Matrix Backup Fixture",
      client_id: APP_CLIENT_ID,
      app_agent_pub_key: linkKey,
    },
  });
  record(
    "fixture app links (auto-approved)",
    link.status === 200 && link.data?.success === true,
    `${link.status} ${JSON.stringify(link.data)?.slice(0, 120)}`,
  );
  if (link.status !== 200) return;

  // Unlinked origins stay out.
  const evilWrite = await api("/backup", {
    method: "POST",
    origin: EVIL_ORIGIN,
    body: { client_id: APP_CLIENT_ID, app_name: "x", label: "evil", data: {} },
  });
  record(
    "write refused for unlinked origin",
    evilWrite.status === 403 && evilWrite.data?.error === "not_linked",
  );

  const crossId = await api("/backup", {
    method: "POST",
    origin: APP_ORIGIN,
    body: { client_id: "someone_else", app_name: "x", label: "evil", data: {} },
  });
  record(
    "write refused for foreign client_id",
    crossId.status === 403 && crossId.data?.error === "client_id_mismatch",
  );

  // Absent slot reads as 404 backup_not_found - THE contract the slot
  // gates build on (absent must be distinguishable from unreadable).
  const absent = await api("/backup/retrieve", {
    method: "POST",
    origin: APP_ORIGIN,
    body: { client_id: APP_CLIENT_ID, label: "matrix-absent" },
  });
  record(
    "absent slot -> 404 backup_not_found",
    absent.status === 404 && absent.data?.error === "backup_not_found",
  );

  // Write + read back.
  const wrote = await api("/backup", {
    method: "POST",
    origin: APP_ORIGIN,
    body: {
      client_id: APP_CLIENT_ID,
      app_name: "Matrix Backup Fixture",
      label: "matrix-test",
      data: canonicalPayload(3),
    },
  });
  record(
    "write accepted for linked origin",
    wrote.status === 200 && wrote.data?.success === true,
    `${wrote.status}`,
  );

  const readBack = await api("/backup/retrieve", {
    method: "POST",
    origin: APP_ORIGIN,
    body: { client_id: APP_CLIENT_ID, label: "matrix-test" },
  });
  record(
    "round-trip preserves the payload",
    readBack.status === 200 &&
      readBack.data?.data?._summary?.totalRecords === 3,
  );

  // /backup/limits advertises the incremental contract.
  const limits = await api("/backup/limits", { origin: APP_ORIGIN });
  record(
    "limits advertised (named labels never rotate)",
    limits.status === 200 && limits.data?.named_labels_rotate === false,
    `${limits.status} ${JSON.stringify(limits.data)?.slice(0, 80)}`,
  );

  // Delete semantics: gone -> 404 on the second attempt (never a silent 200).
  const del = await api("/backup/delete", {
    method: "POST",
    origin: APP_ORIGIN,
    body: { client_id: APP_CLIENT_ID, label: "matrix-test" },
  });
  record(
    "single-label delete succeeds",
    del.status === 200 && del.data?.success === true,
  );
  const delAgain = await api("/backup/delete", {
    method: "POST",
    origin: APP_ORIGIN,
    body: { client_id: APP_CLIENT_ID, label: "matrix-test" },
  });
  record(
    "deleting an absent label -> 404",
    delAgain.status === 404 && delAgain.data?.error === "backup_not_found",
  );

  // ── Identity contract: header on every response, expected_identity gate ──
  const vaultKey = link.data?.vault_agent_pub_key;
  const hdrResp = await fetch(`http://127.0.0.1:${PORT}/backup/limits`, {
    headers: { origin: APP_ORIGIN },
  });
  record(
    "responses state the vault identity in a header",
    hdrResp.headers.get("x-flowsta-vault-identity") === vaultKey,
    `got ${hdrResp.headers.get("x-flowsta-vault-identity")}`,
  );

  const expOk = await api("/backup/retrieve", {
    method: "POST",
    origin: APP_ORIGIN,
    body: {
      client_id: APP_CLIENT_ID,
      label: "matrix-exp-absent",
      expected_identity: vaultKey,
    },
  });
  record(
    "matching expected_identity passes the gate",
    expOk.status === 404 && expOk.data?.error === "backup_not_found",
    `${expOk.status} ${expOk.data?.error}`,
  );

  const expWrong = await api("/backup/retrieve", {
    method: "POST",
    origin: APP_ORIGIN,
    body: {
      client_id: APP_CLIENT_ID,
      label: "matrix-exp-absent",
      expected_identity: linkKey,
    },
  });
  record(
    "foreign expected_identity refused 409",
    expWrong.status === 409 && expWrong.data?.error === "identity_mismatch",
    `${expWrong.status} ${expWrong.data?.error}`,
  );

  const expWrite = await api("/backup", {
    method: "POST",
    origin: APP_ORIGIN,
    body: {
      client_id: APP_CLIENT_ID,
      app_name: "Matrix Backup Fixture",
      label: "matrix-exp-write",
      data: canonicalPayload(1),
      expected_identity: linkKey,
    },
  });
  const expWriteProbe = await api("/backup/retrieve", {
    method: "POST",
    origin: APP_ORIGIN,
    body: { client_id: APP_CLIENT_ID, label: "matrix-exp-write" },
  });
  record(
    "write with foreign expected_identity refused and nothing written",
    expWrite.status === 409 && expWriteProbe.status === 404,
    `write ${expWrite.status}, probe ${expWriteProbe.status}`,
  );

  const expGarbage = await api("/backup/retrieve", {
    method: "POST",
    origin: APP_ORIGIN,
    body: {
      client_id: APP_CLIENT_ID,
      label: "matrix-exp-absent",
      expected_identity: "not-a-key",
    },
  });
  record(
    "undecodable expected_identity refused",
    expGarbage.status === 409,
    `${expGarbage.status} ${expGarbage.data?.error}`,
  );

  // Locked vault: the gate answers from the active-identity marker (backups
  // deliberately keep working while locked).
  const lockForGate = await api("/dev/lock", { method: "POST", body: {} });
  record("lock for identity-gate leg", lockForGate.status === 200);
  const lockedOk = await api("/backup/retrieve", {
    method: "POST",
    origin: APP_ORIGIN,
    body: {
      client_id: APP_CLIENT_ID,
      label: "matrix-exp-absent",
      expected_identity: vaultKey,
    },
  });
  record(
    "locked: matching expected_identity passes via the marker",
    lockedOk.status === 404 && lockedOk.data?.error === "backup_not_found",
    `${lockedOk.status} ${lockedOk.data?.error}`,
  );
  const lockedWrong = await api("/backup/retrieve", {
    method: "POST",
    origin: APP_ORIGIN,
    body: {
      client_id: APP_CLIENT_ID,
      label: "matrix-exp-absent",
      expected_identity: linkKey,
    },
  });
  record(
    "locked: foreign expected_identity still refused",
    lockedWrong.status === 409 &&
      lockedWrong.data?.error === "identity_mismatch",
    `${lockedWrong.status} ${lockedWrong.data?.error}`,
  );
  const unlockAfterGate = await api("/dev/unlock", {
    method: "POST",
    body: {},
  });
  record("unlock after identity-gate leg", unlockAfterGate.status === 200);

  // An app may revoke ITS OWN link (and only from its own origin).
  const evilRevoke = await api("/revoke-identity", {
    method: "POST",
    origin: EVIL_ORIGIN,
    body: { app_name: "Matrix Backup Fixture", app_agent_pub_key: linkKey },
  });
  record(
    "another origin's unlink removes nothing",
    evilRevoke.status === 200 && evilRevoke.data?.removed === false,
    `${evilRevoke.status} ${JSON.stringify(evilRevoke.data)}`,
  );
  const revoke = await api("/revoke-identity", {
    method: "POST",
    origin: APP_ORIGIN,
    body: { app_name: "Matrix Backup Fixture", app_agent_pub_key: linkKey },
  });
  record(
    "app revokes its own link",
    revoke.status === 200 && revoke.data?.removed === true,
    `${revoke.status} ${JSON.stringify(revoke.data)}`,
  );
  const afterRevoke = await api("/backup", {
    method: "POST",
    origin: APP_ORIGIN,
    body: { client_id: APP_CLIENT_ID, app_name: "x", label: "after", data: {} },
  });
  record(
    "writes refused after the app unlinked itself",
    afterRevoke.status === 403 && afterRevoke.data?.error === "not_linked",
  );
}

// ── Password leg ─────────────────────────────────────────────────────
//
// The password protects the vault file, the conductor's db.key and the
// lair keystore together. The field failure was the three disagreeing
// after a change (vault under one password, key store under another):
// lair died on its passphrase at the next launch and the UI said "try
// reinstalling". This leg proves the rotation end to end through the
// real command, then a full lock (conductor + lair stopped) and an unlock
// with the NEW password - the same path a relaunch takes - and that the
// OLD password is refused. Then it changes back so the dev vault stays
// usable.

async function waitForConductor(want, { timeoutMs = 5 * 60 * 1000 } = {}) {
  const deadline = Date.now() + timeoutMs;
  let last = null;
  while (Date.now() < deadline) {
    const r = await api("/dev/status");
    last = r.data?.conductor;
    if (last?.status === want) return last;
    if (last?.status === "error") return last;
    await new Promise((res) => setTimeout(res, 1000));
  }
  return last;
}

async function passwordLeg(current = process.env.VAULT_MATRIX_PASSWORD) {
  console.log(
    "\n── Password leg (change → lock → unlock with new → ready → change back)",
  );
  const CURRENT = current;
  if (!CURRENT) {
    record(
      "password leg",
      true,
      "skipped - set VAULT_MATRIX_PASSWORD to run it",
    );
    return;
  }
  const TEMP = `Matrix-${crypto.randomBytes(6).toString("hex")}-Aa1!`;

  const wrong = await api("/dev/change-password", {
    method: "POST",
    body: { current_password: "definitely-not-it-9", new_password: TEMP },
  });
  record(
    "change refused with the wrong current password",
    wrong.status === 400 && /incorrect/i.test(wrong.data?.description || ""),
    `${wrong.status} ${wrong.data?.description || ""}`,
  );

  const t0 = Date.now();
  const change = await api("/dev/change-password", {
    method: "POST",
    body: { current_password: CURRENT, new_password: TEMP },
  });
  record(
    "change_vault_password succeeds",
    change.status === 200 && change.data?.success === true,
    `${change.status} ${change.data?.description || ""} in ${Math.round((Date.now() - t0) / 1000)}s`,
  );
  if (change.status !== 200) return;

  let st = await waitForConductor("ready");
  record(
    "conductor ready after the change (command returned only once it was)",
    st?.status === "ready",
    JSON.stringify(st),
  );
  const dev = await api("/dev/status");
  record(
    "previous keystore removed after the new stack came up",
    dev.data?.old_keystores === 0,
    `old_keystores=${dev.data?.old_keystores}`,
  );

  // Full lock stops conductor + lair; the unlock re-inits/starts lair under
  // the cached passphrase and decrypts the vault file - the relaunch path.
  const lock = await api("/dev/lock", { method: "POST", body: {} });
  record("/dev/lock", lock.status === 200);
  const old = await api("/dev/unlock-with-password", {
    method: "POST",
    body: { password: CURRENT },
  });
  record(
    "OLD password refused after the change",
    old.status === 403,
    `${old.status}`,
  );
  const fresh = await api("/dev/unlock-with-password", {
    method: "POST",
    body: { password: TEMP },
  });
  record(
    "NEW password unlocks the vault",
    fresh.status === 200 && fresh.data?.success === true,
    `${fresh.status} ${fresh.data?.description || ""}`,
  );
  st = await waitForConductor("ready");
  record(
    "conductor + key store come up under the NEW password",
    st?.status === "ready",
    JSON.stringify(st),
  );

  // A sign still works (lair holds the device key it re-imported).
  const probe = await api("/status");
  record(
    "/status unlocked after the round trip",
    probe.status === 200 && probe.data?.unlocked === true,
  );

  // Change back so the dev vault keeps its known password.
  const back = await api("/dev/change-password", {
    method: "POST",
    body: { current_password: TEMP, new_password: CURRENT },
  });
  record(
    "changed back to the original password",
    back.status === 200,
    `${back.status} ${back.data?.description || ""}`,
  );
  st = await waitForConductor("ready");
  record(
    "conductor ready after changing back",
    st?.status === "ready",
    JSON.stringify(st),
  );
  const lock2 = await api("/dev/lock", { method: "POST", body: {} });
  const orig = await api("/dev/unlock-with-password", {
    method: "POST",
    body: { password: CURRENT },
  });
  record(
    "original password unlocks again",
    lock2.status === 200 && orig.status === 200,
    `${orig.status}`,
  );
  st = await waitForConductor("ready");
  record(
    "conductor ready on the original password",
    st?.status === "ready",
    JSON.stringify(st),
  );
}

// ── Email grants leg ─────────────────────────────────────────────────
//
// The rule under test: an email reaches an app only through a grant the
// user made in a Vault dialog. Without one, /status carries no `email`
// for any origin (first-party pages still get `web_email`, as before) and
// /authenticate with `scopes: ["email"]` answers without an address when
// nothing can be granted (unregistered client_id, or an unverified email -
// the harness vault is never verified). The positive path (dialog → grant
// → email in the response) is a by-eye item: it needs a registered
// app and a verified staging identity.

async function grantsLeg() {
  console.log("\n── Email grants leg");
  const first = await api("/status");
  record(
    "/status (Flowsta origin) has no `email` field without a grant",
    first.status === 200 && !("email" in (first.data || {})),
    JSON.stringify(Object.keys(first.data || {})),
  );
  const evil = await api("/status", { origin: EVIL_ORIGIN });
  record(
    "/status (other origin) has no `email` and no `web_email`",
    evil.status === 200 &&
      !("email" in (evil.data || {})) &&
      evil.data?.web_email == null,
  );

  const challenge = Buffer.from(
    `matrix-grants-${randomHash().slice(0, 16)}`,
  ).toString("base64");
  const noApp = await api("/authenticate", {
    method: "POST",
    body: {
      app_name: "Matrix",
      challenge,
      reason: "grants leg",
      scopes: ["email"],
    },
  });
  record(
    "/authenticate with scopes but no client_id: signs, shares no email",
    noApp.status === 200 &&
      !!noApp.data?.signature &&
      noApp.data?.email === undefined,
    `${noApp.status}`,
  );
  const unknownApp = await api("/authenticate", {
    method: "POST",
    body: {
      app_name: "Matrix",
      challenge,
      reason: "grants leg",
      client_id: "flowsta_app_does_not_exist",
      scopes: ["email"],
    },
  });
  record(
    "/authenticate with an unregistered client_id + email scope: signs, shares no email",
    unknownApp.status === 200 &&
      !!unknownApp.data?.signature &&
      unknownApp.data?.email === undefined,
    `${unknownApp.status}`,
  );
  const after = await api("/status");
  record(
    "still no `email` on /status afterwards",
    after.status === 200 && !("email" in (after.data || {})),
  );

  // A grant belongs to the page that asked. With a registered app that has
  // the email scope and a vault whose email is verified (a staging
  // identity), an origin that is neither a Flowsta page nor the app's linked
  // page gets the dialog (auto-approved here) and may be handed the address
  // for that one answer, but files NO grant under the app's client_id; a
  // Flowsta page does. Observed through /dev/status.email_grants.
  if (APP_CLIENT_ID) {
    const dev0 = await api("/dev/status");
    const grants0 = dev0.data?.email_grants || [];
    if (dev0.status !== 200) {
      record(
        "grant binding probe skipped - /dev/status unavailable (needs FLOWSTA_VAULT_AUTO_APPROVE=1)",
        true,
      );
    } else if (grants0.includes(APP_CLIENT_ID)) {
      record(
        `grant binding probe skipped - ${APP_CLIENT_ID.slice(0, 20)}… already holds a grant in this vault`,
        true,
      );
    } else {
      const ch2 = Buffer.from(
        `matrix-bind-${randomHash().slice(0, 16)}`,
      ).toString("base64");
      const evilAuth = await api("/authenticate", {
        method: "POST",
        origin: EVIL_ORIGIN,
        body: {
          app_name: "Matrix",
          challenge: ch2,
          reason: "grants leg",
          client_id: APP_CLIENT_ID,
          scopes: ["email"],
        },
      });
      const dev1 = await api("/dev/status");
      record(
        "unbound origin + registered app + email scope: signs, files NO grant",
        evilAuth.status === 200 &&
          !!evilAuth.data?.signature &&
          !(dev1.data?.email_grants || []).includes(APP_CLIENT_ID),
        `${evilAuth.status} email=${evilAuth.data?.email ? "shared for this answer" : "none"} grants=${JSON.stringify(dev1.data?.email_grants || [])}`,
      );
      const boundAuth = await api("/authenticate", {
        method: "POST",
        body: {
          app_name: "Matrix",
          challenge: ch2,
          reason: "grants leg",
          client_id: APP_CLIENT_ID,
          scopes: ["email"],
        },
      });
      const dev2 = await api("/dev/status");
      const boundRecorded = (dev2.data?.email_grants || []).includes(
        APP_CLIENT_ID,
      );
      record(
        "Flowsta origin + same app: signs and (verified email) files the grant",
        boundAuth.status === 200 &&
          !!boundAuth.data?.signature &&
          (boundRecorded || !boundAuth.data?.email),
        `${boundAuth.status} email=${boundAuth.data?.email ? "shared" : "none (unverified vault → nothing to grant)"} recorded=${boundRecorded}`,
      );
      // The Vault's activity log saw both: the sign-in and, when a grant was
      // filed, the email share (newest first on /dev/status.activity).
      const acts = dev2.data?.activity || [];
      record(
        "activity log recorded the sign-in (and the email share when granted)",
        acts.includes("sign_in") &&
          (!boundRecorded || acts.includes("email_shared")),
        JSON.stringify(acts.slice(0, 5)),
      );
    }
  } else {
    record(
      "grant binding probe skipped - set VAULT_MATRIX_APP_CLIENT_ID (a registered app with the email scope)",
      true,
    );
  }
}

// ── Remembered-site leg ──────────────────────────────────────────────
//
// "Remember this site" must mean it: a remembered origin signs in with no
// dialog (the activity line says so), the memory survives a lock + unlock,
// and forgetting it brings the dialog back. Runs inside the full phase.

async function rememberedSiteLeg() {
  console.log("\n── Remembered-site leg");
  const origin = "https://remembered.example";
  const dev0 = await api("/dev/status");
  if (dev0.status !== 200) {
    record("remembered-site leg skipped - not a harness build", true);
    return;
  }
  const signIn = async () => {
    const challenge = Buffer.from(
      `matrix-remember-${randomHash().slice(0, 16)}`,
    ).toString("base64");
    const r = await api("/authenticate", {
      method: "POST",
      origin,
      body: {
        app_name: "Remembered",
        challenge,
        reason: "Sign in to Remembered",
      },
    });
    const d = await api("/dev/status");
    return { status: r.status, last: d.data?.activity_last };
  };
  const before = await signIn();
  record(
    'not remembered yet: sign-in logged without the "remembered" note',
    before.status === 200 &&
      before.last?.kind === "sign_in" &&
      !(before.last?.detail || "").includes("Remembered"),
    JSON.stringify(before.last),
  );
  const rem = await api("/dev/remember-origin", {
    method: "POST",
    body: { origin },
  });
  record(
    "remember the origin (what the tick does)",
    rem.status === 200 && rem.data?.remembered === true,
  );
  const after = await signIn();
  record(
    'remembered: the sign-in is logged as "Remembered site - no dialog"',
    after.status === 200 &&
      after.last?.kind === "sign_in" &&
      (after.last?.detail || "").includes("Remembered"),
    JSON.stringify(after.last),
  );
  // Survives a lock + unlock (the store is on disk, not in the session).
  await api("/dev/lock", { method: "POST" });
  const unl = await api("/dev/unlock", { method: "POST" });
  record("unlock after lock (harness)", unl.status === 200);
  const ready = await (async () => {
    const deadline = Date.now() + 120_000;
    while (Date.now() < deadline) {
      const d = await api("/dev/status");
      if (d.data?.conductor?.status === "ready") return true;
      await new Promise((r) => setTimeout(r, 2000));
    }
    return false;
  })();
  record("conductor ready after relock", ready);
  const again = await signIn();
  record(
    "still remembered after lock + unlock",
    again.status === 200 && (again.last?.detail || "").includes("Remembered"),
    JSON.stringify(again.last),
  );
  const forget = await api("/dev/remember-origin", {
    method: "POST",
    body: { origin, forget: true },
  });
  const gone = await signIn();
  record(
    'forgotten: the next sign-in asks again (no "remembered" note)',
    forget.status === 200 &&
      gone.status === 200 &&
      !(gone.last?.detail || "").includes("Remembered"),
    JSON.stringify(gone.last),
  );
}

// ── Create-identity leg ──────────────────────────────────────────────
//
// The wizard's create path, headlessly, on a FRESH instance: register the
// device key with Flowsta, build the vault, conductor up, the identity
// visible on /status, the server able to sign it in, the activity log
// saying "Created", lock, wrong password refused, right password unlocks.
// Then (second fresh instance) the offline restore from the same phrase
// lands on the same agent key and logs "Restored", and the account layer
// (email) reattaches from Flowsta by itself.

async function vaultFetch(
  port,
  path,
  { method = "GET", body, origin = ORIGIN } = {},
) {
  const headers = { "content-type": "application/json" };
  if (origin) headers.origin = origin;
  const resp = await fetch(`http://127.0.0.1:${port}${path}`, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await resp.json().catch(() => null);
  return { status: resp.status, data };
}

async function waitConductorReady(port, secs) {
  const deadline = Date.now() + secs * 1000;
  while (Date.now() < deadline) {
    const d = await vaultFetch(port, "/dev/status").catch(() => null);
    if (d?.data?.conductor?.status === "ready") return true;
    await new Promise((r) => setTimeout(r, 2000));
  }
  return false;
}

/** Cells (not just the admin API) ready: a real zome-backed read succeeds.
 *  `GET /signatures` (a Flowsta-origin bridge call) runs the same readiness
 *  probe the Overview's poll runs, so it is the honest measure - nothing
 *  else polls in a headless instance, and /dev/status.cells_ready only
 *  flips once something has. Returns the seconds it took, or -1 on timeout. */
async function waitCellsReady(port, secs) {
  const t0 = Date.now();
  const deadline = t0 + secs * 1000;
  while (Date.now() < deadline) {
    const r = await vaultFetch(port, "/signatures").catch(() => null);
    if (r?.status === 200 && Array.isArray(r.data?.signatures))
      return Math.round((Date.now() - t0) / 1000);
    await new Promise((r2) => setTimeout(r2, 2000));
  }
  return -1;
}

async function waitFor(port, predicate, secs) {
  const deadline = Date.now() + secs * 1000;
  while (Date.now() < deadline) {
    const d = await vaultFetch(port, "/dev/status").catch(() => null);
    const st = await vaultFetch(port, "/status").catch(() => null);
    if (predicate(st?.data, d?.data)) return true;
    await new Promise((r) => setTimeout(r, 2000));
  }
  return false;
}

/** The two network lines as /dev/status reports them: { 'holochain-0.6': state, 'holochain-0.7': state }. */
async function linesOf(port) {
  const d = await vaultFetch(port, "/dev/status").catch(() => null);
  return Object.fromEntries(
    (d?.data?.holochain_lines || []).map((l) => [l.generation, l.state]),
  );
}
async function devOf(port) {
  return (await vaultFetch(port, "/dev/status").catch(() => null))?.data || {};
}
/** Current rows and amendments the way the Overview counts them: a row named by
 *  another row's `supersedes` is folded under it. Returns what did not fold too. */
function foldCounts(signatures) {
  const hashes = new Set(signatures.map((x) => x.action_hash));
  const superseded = new Set(
    signatures.map((x) => x.supersedes).filter((h) => h && hashes.has(h)),
  );
  const dangling = signatures
    .filter((x) => x.supersedes && !hashes.has(x.supersedes))
    .map((x) => x.supersedes);
  return {
    total: signatures.length,
    current: signatures.length - superseded.size,
    amendments: superseded.size,
    dangling,
  };
}
/** 1.7.0: what a born identity's instance must say once its conductor is ready. */
async function bornLineChecks(port) {
  const cellSecs = await waitCellsReady(port, 120);
  record(
    "cells ready on the new network within two minutes",
    cellSecs >= 0,
    `${cellSecs} s`,
  );
  const dev = await devOf(port);
  record(
    "/dev/status.cells_ready (the badge's measure) is true once the cells answered",
    dev.cells_ready === true,
    JSON.stringify({ cells_ready: dev.cells_ready }),
  );
  const lines = await linesOf(port);
  record(
    "lines: 0.7 serving, 0.6 off for an identity born on 1.7.0",
    lines["holochain-0.7"] === "serving" && lines["holochain-0.6"] === "off",
    JSON.stringify(lines),
  );
  record(
    "move marker: born here, 0.7 is the line, no 0.6 line needed",
    dev.move?.moved === true &&
      dev.move?.marker?.born === true &&
      dev.move?.marker?.line_06_needed === false &&
      dev.move?.line === "V07",
    JSON.stringify({
      moved: dev.move?.moved,
      born: dev.move?.marker?.born,
      line_06_needed: dev.move?.marker?.line_06_needed,
      line: dev.move?.line,
    }),
  );
  // A first device with a key of its own publishes nothing that ties that
  // key to the identity until it shows itself (the devices leg checks the
  // publishing after a signature); one on the identity's key publishes in
  // a devices round.
  if ((await devOf(port)).enrollment_waits === true) {
    await new Promise((r) => setTimeout(r, 90_000));
    const d = await devOf(port);
    record(
      "enrollment key waits for this device's first public record: still held after a devices round",
      d.enrollment_07 === "pending" && d.enrollment_waits === true,
      `enrollment_07=${d.enrollment_07}`,
    );
    return;
  }
  const published = await (async () => {
    const deadline = Date.now() + 150_000;
    while (Date.now() < deadline) {
      const d = await devOf(port);
      if (d.enrollment_07 === "published") return true;
      await new Promise((r) => setTimeout(r, 5000));
    }
    return false;
  })();
  record(
    "enrollment key published on identity 1.5 within a devices round (pending note, then published)",
    published,
    `enrollment_07=${(await devOf(port)).enrollment_07}`,
  );
}

async function createLeg() {
  console.log("\n── Create-identity leg");
  const port = Number(process.env.VAULT_MATRIX_PORT || 0);
  if (!port) {
    record(
      "create leg skipped - set VAULT_MATRIX_PORT to a FRESH test instance",
      true,
    );
    return;
  }
  const restorePort = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  const password =
    process.env.VAULT_MATRIX_PASSWORD ||
    `Matrix-create-${randomHash().slice(0, 12)}!`;
  const email = `matrix-create-${Date.now()}@example.com`;

  const fresh = await vaultFetch(port, "/status");
  record(
    "fresh instance: no identity yet",
    fresh.status === 200 && fresh.data?.initialized === false,
    JSON.stringify(fresh.data),
  );
  const dev0 = await vaultFetch(port, "/dev/status");
  if (dev0.status !== 200) {
    record(
      "create leg skipped - instance is not a harness build (/dev/status 404)",
      true,
    );
    return;
  }
  if (fresh.data?.initialized !== false) {
    record("create leg skipped - instance already holds an identity", true);
    return;
  }

  const t0 = Date.now();
  const created = await vaultFetch(port, "/dev/setup-identity", {
    method: "POST",
    body: { api_url: API, password, email, display_name: "Matrix Create" },
  });
  record(
    "create: registered with Flowsta + vault built (wizard path, headless)",
    created.status === 200 &&
      !!created.data?.agent_pub_key &&
      !!created.data?.phrase,
    `${created.status} ${created.data?.error || ""} ${created.data?.description || ""} in ${Date.now() - t0} ms`,
  );
  if (created.status !== 200) return;
  const { agent_pub_key: agent, did, phrase } = created.data;

  record("conductor ready after create", await waitConductorReady(port, 120));
  await bornLineChecks(port);
  const st = await vaultFetch(port, "/status");
  record(
    "/status: unlocked, initialized, the new agent key + DID, email held for Flowsta pages",
    st.data?.unlocked === true &&
      st.data?.initialized === true &&
      st.data?.agent_pub_key === agent &&
      st.data?.did === did &&
      st.data?.web_email === email,
    JSON.stringify({
      agent: st.data?.agent_pub_key === agent,
      did: st.data?.did === did,
      email: st.data?.web_email,
    }),
  );

  // Flowsta knows the key: a login challenge signed by this vault is accepted.
  const chResp = await fetch(`${API}/auth/vault/challenge`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ client_id: "flowsta" }),
  }).catch(() => null);
  const ch = chResp ? await chResp.json().catch(() => ({})) : {};
  if (!ch.challenge) {
    record(
      `Flowsta challenge unavailable (${chResp?.status || "no response"}${chResp?.status === 429 ? " - staging limiter; wait 15 min" : ""}) - the sign-in, reattach and confirm checks below cannot pass`,
      false,
      JSON.stringify(ch).slice(0, 120),
    );
  }
  const signed = await vaultFetch(port, "/authenticate", {
    method: "POST",
    body: {
      app_name: "Flowsta",
      challenge: Buffer.from(ch.challenge || "").toString("base64"),
      reason: "Sign in to Matrix",
    },
  });
  const tok = await fetch(`${API}/auth/vault/token`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      challenge: ch.challenge,
      agent_pub_key: agent,
      signature: signed.data?.signature,
    }),
  }).then(async (r) => ({
    status: r.status,
    data: await r.json().catch(() => ({})),
  }));
  record(
    "Flowsta signs the new identity in (registration is real)",
    signed.status === 200 && tok.status === 200 && !!tok.data?.token,
    `authenticate ${signed.status}, token ${tok.status} ${tok.data?.error || ""}`,
  );
  record(
    "…and it is a device-hosted account",
    tok.data?.user?.hostingModel === "device-hosted",
    `hostingModel=${tok.data?.user?.hostingModel}`,
  );

  const dev1 = await vaultFetch(port, "/dev/status");
  record(
    "activity log says the identity was created here",
    (dev1.data?.activity || []).includes("identity_created"),
    JSON.stringify(dev1.data?.activity || []),
  );

  // Lock; the wrong password is refused; the right one unlocks and the conductor returns.
  const locked = await vaultFetch(port, "/dev/lock", { method: "POST" });
  const stL = await vaultFetch(port, "/status");
  record(
    "lock: /status reports locked, identity still initialized",
    locked.status === 200 &&
      stL.data?.unlocked === false &&
      stL.data?.initialized === true,
  );
  const wrong = await vaultFetch(port, "/dev/unlock-with-password", {
    method: "POST",
    body: { password: password + "x" },
  });
  record(
    "wrong password refused",
    wrong.status !== 200 || wrong.data?.success !== true,
    `${wrong.status}`,
  );
  const right = await vaultFetch(port, "/dev/unlock-with-password", {
    method: "POST",
    body: { password },
  });
  record(
    "right password unlocks the new vault",
    right.status === 200 &&
      right.data?.success === true &&
      (right.data?.agent_pub_key === agent || right.data?.already_unlocked),
    `${right.status} ${right.data?.error || ""}`,
  );
  record(
    "conductor ready again after unlock",
    await waitConductorReady(port, 120),
  );
  // Phase 2: the first unlock of a legacy layout moves the identity into
  // identities/<partition key>/ (relocate.rs). The harness reports the layout.
  const devAfter = await vaultFetch(port, "/dev/status");
  record(
    "unlock moved the identity into its partition (layout: partitioned)",
    devAfter.data?.layout === "partitioned",
    `${devAfter.data?.layout} ${(devAfter.data?.identity_root || "").split("/").slice(-2).join("/")}`,
  );

  // The password leg on an identity with only the 0.7 key store and db.key.
  PORT = port;
  await passwordLeg(password);
  if (!restorePort) {
    record(
      "restore twin skipped - set VAULT_MATRIX_RESTORE_PORT to a second FRESH instance",
      true,
    );
    return;
  }
  const fresh2 = await vaultFetch(restorePort, "/status");
  if (fresh2.data?.initialized !== false) {
    record(
      "restore twin skipped - second instance already holds an identity",
      true,
    );
    return;
  }
  const t1 = Date.now();
  const restored = await vaultFetch(restorePort, "/dev/setup-identity", {
    method: "POST",
    body: { api_url: API, password, phrase, restore: true },
  });
  record(
    "restore (offline path) from the same phrase on a second fresh instance",
    restored.status === 200 && restored.data?.restored === true,
    `${restored.status} ${restored.data?.error || ""} in ${Date.now() - t1} ms`,
  );
  if (restored.status !== 200) return;
  record(
    "same agent key and DID as the created identity",
    restored.data?.agent_pub_key === agent && restored.data?.did === did,
    `${(restored.data?.agent_pub_key || "").slice(0, 16)}… vs ${agent.slice(0, 16)}…`,
  );
  record(
    "conductor ready after restore",
    await waitConductorReady(restorePort, 120),
  );
  const dev2 = await vaultFetch(restorePort, "/dev/status");
  record(
    "activity log says the identity was restored here",
    (dev2.data?.activity || []).includes("identity_restored"),
    JSON.stringify(dev2.data?.activity || []),
  );
  // The account layer (display name, picture, username) reattaches from
  // Flowsta by itself once the vault is unlocked online. The EMAIL does not:
  // Flowsta holds only its hash, so a restored vault has none until the
  // person re-enters it on the Overview, where it is checked against the
  // hash. Both facts are asserted.
  await vaultFetch(restorePort, "/dev/lock", { method: "POST", body: {} });
  await vaultFetch(restorePort, "/dev/unlock", { method: "POST", body: {} });
  // The reconcile is chained behind the post-unlock network checks, so it
  // can take a few minutes on staging - wait generously.
  // /status filters profile fields by the caller's granted scopes, so the
  // harness reads the config itself via /dev/identity.
  const devIdentity = async () =>
    (await vaultFetch(restorePort, "/dev/identity")).data || {};
  const reattached = await (async () => {
    const deadline = Date.now() + 300_000;
    while (Date.now() < deadline) {
      const id = await devIdentity();
      if (id.display_name === "Matrix Create") return true;
      await new Promise((r) => setTimeout(r, 3000));
    }
    return false;
  })();
  const idR = await devIdentity();
  record(
    "account layer reattached by itself after unlock: display name (and picture) are back",
    reattached && idR.profile_picture_len > 0,
    `display_name=${idR.display_name} picture_len=${idR.profile_picture_len}`,
  );
  record(
    "the email is NOT back by itself (Flowsta holds only its hash) - the Overview asks for it",
    idR.web_email == null,
    `web_email=${idR.web_email}`,
  );
  // The Overview's step: re-enter the address; the server checks the hash.
  const wrongEmail = await vaultFetch(restorePort, "/dev/confirm-email", {
    method: "POST",
    body: { api_url: API, email: `wrong-${email}` },
  });
  record(
    "re-entering a WRONG email is refused (email_mismatch)",
    wrongEmail.status === 403 && wrongEmail.data?.error === "email_mismatch",
    `${wrongEmail.status} ${wrongEmail.data?.error || ""}`,
  );
  const rightEmail = await vaultFetch(restorePort, "/dev/confirm-email", {
    method: "POST",
    body: { api_url: API, email: email.toUpperCase() },
  });
  const idE = await devIdentity();
  const devE = await vaultFetch(restorePort, "/dev/status");
  record(
    "re-entering the registered email (any case) is confirmed and stored; activity says so",
    rightEmail.status === 200 &&
      idE.web_email === email &&
      (devE.data?.activity || []).includes("email_added"),
    `${rightEmail.status} web_email=${idE.web_email} activity=${JSON.stringify((devE.data?.activity || []).slice(0, 3))}`,
  );
}

// ───────────────────────── 1.5.0 switcher leg ─────────────────────────
//
// One fresh instance holds TWO identities (A created, B added while locked),
// the harness switches between them the way the unlock picker does, and
// asserts what apps see: /status.active_identity + identity_epoch, the
// per-identity link lists, the one-agent-one-identity refusal, GET
// expected_identity, the claim nonce. A second fresh instance (optional)
// proves claims never cross instances and runs reset -> restore -> email.
const SWITCHER_CLIENT_ID =
  process.env.VAULT_MATRIX_APP_CLIENT_ID ||
  "flowsta_app_2f0660aa9c7afdda85e8e8fc88e59cbcce79921cdecf9c81a2cbba8e34420a9b"; // staging fixture app
const SWITCHER_APP_ORIGIN = "https://switcher-matrix.example";
function fakeAgentKey() {
  // 39 bytes: 0x84 0x20 0x24 prefix + 32 random + 4 - the Vault only needs it to decode.
  const raw = Buffer.concat([
    Buffer.from([0x84, 0x20, 0x24]),
    crypto.randomBytes(36),
  ]);
  return (
    "u" +
    raw
      .toString("base64")
      .replace(/\+/g, "-")
      .replace(/\//g, "_")
      .replace(/=+$/, "")
  );
}
async function switcherLeg() {
  console.log("\n── 1.5.0 switcher leg");
  const port = Number(process.env.VAULT_MATRIX_PORT || 0);
  if (!port) {
    record(
      "switcher leg skipped - set VAULT_MATRIX_PORT to a FRESH test instance",
      true,
    );
    return;
  }
  const port2 = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  const dev0 = await vaultFetch(port, "/dev/status");
  if (dev0.status !== 200) {
    record(
      "switcher leg skipped - not a harness build (/dev/status 404)",
      true,
    );
    return;
  }
  const fresh = await vaultFetch(port, "/status");
  if (fresh.data?.initialized !== false) {
    record("switcher leg skipped - instance already holds an identity", true);
    return;
  }
  const stamp = Date.now();
  const pwA = `Matrix-A-${randomHash().slice(0, 10)}!`;
  const pwB = `Matrix-B-${randomHash().slice(0, 10)}!`;
  const emailA = `matrix-sw-a-${stamp}@example.com`;
  const emailB = `matrix-sw-b-${stamp}@example.com`;
  const ids = async (p = port) =>
    (await vaultFetch(p, "/dev/identities")).data || {};
  const status = async (p = port) =>
    (await vaultFetch(p, "/status")).data || {};
  const devStatus = async (p = port) =>
    (await vaultFetch(p, "/dev/status")).data || {};
  const link = async (agent, opts = {}) =>
    vaultFetch(port, "/link-identity", {
      method: "POST",
      origin: SWITCHER_APP_ORIGIN,
      body: {
        app_name: "Matrix switcher app",
        client_id: SWITCHER_CLIENT_ID,
        app_agent_pub_key: agent,
        ...opts,
      },
    });
  const linkStatus = async (agent, expected) =>
    vaultFetch(
      port,
      `/link-status?client_id=${encodeURIComponent(SWITCHER_CLIENT_ID)}&app_agent_pub_key=${encodeURIComponent(agent)}${expected ? `&expected_identity=${encodeURIComponent(expected)}` : ""}`,
      { origin: SWITCHER_APP_ORIGIN },
    );

  // 1. A is created; born in its own partition; the status fields exist.
  const a = await vaultFetch(port, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: pwA,
      email: emailA,
      display_name: "Matrix A",
    },
  });
  record(
    "A created (registered with Flowsta, vault built)",
    a.status === 200 && !!a.data?.agent_pub_key,
    `${a.status} ${a.data?.error || ""} ${a.data?.description || ""}`,
  );
  if (a.status !== 200) return;
  const agentA = a.data.agent_pub_key;
  const phraseA = a.data.phrase;
  record("conductor ready after A", await waitConductorReady(port, 120));
  {
    const secs = await waitCellsReady(port, 300);
    record(
      "cells ready after A is created (budget 300 s)",
      secs >= 0,
      `${secs} s`,
    );
  }
  let st = await status();
  const e0 = Number(st.identity_epoch);
  record(
    "/status carries active_identity (= A), instance_id, identity_epoch, claims[]",
    st.active_identity === agentA &&
      typeof st.instance_id === "string" &&
      st.instance_id.length > 0 &&
      Number.isInteger(e0) &&
      Array.isArray(st.claims),
    JSON.stringify({
      active: st.active_identity === agentA,
      instance: !!st.instance_id,
      epoch: st.identity_epoch,
      claims: st.claims,
    }),
  );
  const instanceId = st.instance_id;
  let l = await ids();
  const keyA = (l.identities || []).find((x) => x.active)?.key;
  record(
    "one identity on the device, A active, born partitioned (16-hex key, no legacy root)",
    (l.identities || []).length === 1 && /^[0-9a-f]{16}$/.test(keyA || ""),
    JSON.stringify((l.identities || []).map((x) => [x.key, x.active])),
  );
  record(
    "/dev/status layout: partitioned",
    (await devStatus()).layout === "partitioned",
  );

  // An app linked under A alone, from its own origin (for the picker checks below).
  const ONLY_A = "https://only-a-matrix.example";
  await vaultFetch(port, "/dev/devices", {
    method: "POST",
    body: {
      op: "connect",
      client_id: "matrix_only_a",
      app_name: "Matrix Only A",
      origin: ONLY_A,
      app_agent_pub_key: "matrix-only-a-key",
    },
  });

  // 2. One live vault: adding while UNLOCKED is refused.
  const addUnlocked = await vaultFetch(port, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: pwB,
      email: emailB,
      display_name: "Matrix B",
    },
  });
  record(
    "adding an identity while unlocked is refused (one live vault)",
    addUnlocked.status === 409 && addUnlocked.data?.error === "already_set_up",
    `${addUnlocked.status} ${addUnlocked.data?.error}`,
  );

  // 3. Lock, add B beside A.
  await vaultFetch(port, "/dev/lock", { method: "POST" });
  st = await status();
  record(
    "locked: /status still names the identity it holds (active_identity = A while locked)",
    st.unlocked === false && st.active_identity === agentA,
    JSON.stringify({
      unlocked: st.unlocked,
      active: st.active_identity === agentA,
    }),
  );
  const b = await vaultFetch(port, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: pwB,
      email: emailB,
      display_name: "Matrix B",
    },
  });
  record(
    "B added while locked (second partition, its own keys)",
    b.status === 200 &&
      !!b.data?.agent_pub_key &&
      b.data.agent_pub_key !== agentA,
    `${b.status} ${b.data?.error || ""} ${b.data?.description || ""}`,
  );
  if (b.status !== 200) return;
  const agentB = b.data.agent_pub_key;
  const phraseB = b.data.phrase;
  record("conductor ready after B", await waitConductorReady(port, 120));
  {
    const secs = await waitCellsReady(port, 300);
    record(
      "cells ready after B is added (budget 300 s)",
      secs >= 0,
      `${secs} s`,
    );
  }
  l = await ids();
  const keyB = (l.identities || []).find((x) => x.active)?.key;
  record(
    "two identities on the device, B active, both partitioned, labels carry the names",
    (l.identities || []).length === 2 &&
      keyB &&
      keyB !== keyA &&
      (l.identities || []).every((x) => /^[0-9a-f]{16}$/.test(x.key)) &&
      (l.identities || []).some((x) => x.label?.display_name === "Matrix A") &&
      (l.identities || []).some((x) => x.label?.display_name === "Matrix B"),
    JSON.stringify(
      (l.identities || []).map((x) => [x.key, x.active, x.label?.display_name]),
    ),
  );
  st = await status();
  record(
    "/status: active_identity = B, epoch +1, same instance_id",
    st.active_identity === agentB &&
      Number(st.identity_epoch) === e0 + 1 &&
      st.instance_id === instanceId,
    JSON.stringify({
      active: st.active_identity === agentB,
      epoch: st.identity_epoch,
      want: e0 + 1,
      sameInstance: st.instance_id === instanceId,
    }),
  );

  // 4. An app links its agent X under B.
  const X = fakeAgentKey();
  const Y = fakeAgentKey();
  const lx = await link(X);
  record(
    "app agent X links under B",
    lx.status === 200 && lx.data?.vault_agent_pub_key === agentB,
    `${lx.status} ${lx.data?.error || ""} ${lx.data?.description || ""}`,
  );
  const lsB = await linkStatus(X);
  record(
    "link-status: X is linked under B",
    lsB.status === 200 &&
      (lsB.data?.linked === true || lsB.data?.state === "linked"),
    `${lsB.status} ${JSON.stringify(lsB.data)}`,
  );
  const lsWrong = await linkStatus(X, agentA);
  record(
    "GET link-status with expected_identity = A while B is active -> 409 identity_mismatch",
    lsWrong.status === 409 && lsWrong.data?.error === "identity_mismatch",
    `${lsWrong.status} ${lsWrong.data?.error}`,
  );
  const lsRight = await linkStatus(X, agentB);
  record(
    "GET link-status with expected_identity = B -> 200",
    lsRight.status === 200,
    `${lsRight.status}`,
  );

  // An app linked under B alone, from its own origin (for the picker and
  // the erased-identity checks below).
  const ONLY_B = "https://only-b-matrix.example";
  await vaultFetch(port, "/dev/devices", {
    method: "POST",
    body: {
      op: "connect",
      client_id: "matrix_only_b",
      app_name: "Matrix Only B",
      origin: ONLY_B,
      app_agent_pub_key: "matrix-only-b-key",
    },
  });
  // (origin null: a local program, no Origin header)
  const guess = (origin, key) =>
    vaultFetch(port, `/status?expected_identity=${encodeURIComponent(key)}`, {
      origin,
    });
  const sameAnswer = (x, y) =>
    x.status === y.status &&
    JSON.stringify({ ...x.data, instance_id: undefined }) ===
      JSON.stringify({ ...y.data, instance_id: undefined });

  // 5. Switch to A the picker's way: lock, select, unlock with A's password.
  const selUnlocked = await vaultFetch(port, "/dev/select-identity", {
    method: "POST",
    body: { key: keyA },
  });
  record(
    "select while unlocked is refused",
    selUnlocked.status === 409,
    `${selUnlocked.status} ${selUnlocked.data?.description || ""}`,
  );
  await vaultFetch(port, "/dev/lock", { method: "POST" });
  const selA = await vaultFetch(port, "/dev/select-identity", {
    method: "POST",
    body: { key: keyA },
  });
  record(
    "locked: select A",
    selA.status === 200 && selA.data?.selected?.key === keyA,
    `${selA.status} ${selA.data?.description || ""}`,
  );
  // The picker state: A is selected and nothing is unlocked. Until A is
  // unlocked this Vault still holds B: /status and the identity check say
  // so alike. Who is entitled to an answer at entry is read from the folder
  // of the identity the request NAMES, not from the lists now loaded (A's).
  {
    const stPick = await status();
    record(
      "picker: A selected, not unlocked - /status says locked and still names B",
      stPick.unlocked === false && stPick.active_identity === agentB,
      JSON.stringify({
        unlocked: stPick.unlocked,
        namesB: stPick.active_identity === agentB,
        namesA: stPick.active_identity === agentA,
      }),
    );
    const okB = await guess(null, agentB);
    const noA = await guess(null, agentA);
    record(
      "picker: the identity check agrees with /status (expecting B passes, expecting A is refused)",
      okB.status === 200 &&
        noA.status === 409 &&
        noA.data?.error === "identity_mismatch",
      `${okB.status} ${noA.status} ${noA.data?.error}`,
    );
    const appA = await guess(ONLY_A, agentA);
    record(
      "picker: an app linked under A, naming A, is told at once that this Vault holds another identity",
      appA.status === 409 && appA.data?.error === "identity_mismatch",
      `${appA.status} ${appA.data?.error}`,
    );
    const appBnamesA = await guess(ONLY_B, agentA);
    const appBnamesNobody = await guess(ONLY_B, fakeAgentKey());
    record(
      "picker: an app with no history under A gets no early answer about A",
      appBnamesA.status === 200 && sameAnswer(appBnamesA, appBnamesNobody),
      `${appBnamesA.status} ${appBnamesNobody.status}`,
    );
    const strangerA = await guess("https://stranger.example", agentA);
    const strangerB = await guess("https://stranger.example", agentB);
    record(
      "picker: a site with no history cannot tell which identity is held or selected",
      strangerA.status === 200 &&
        sameAnswer(strangerA, strangerB) &&
        !strangerA.data?.active_identity &&
        !strangerA.data?.agent_pub_key,
      `${strangerA.status} ${strangerB.status}`,
    );
  }
  const wrongPw = await vaultFetch(port, "/dev/unlock-with-password", {
    method: "POST",
    body: { password: pwB },
  });
  record(
    "B's password does not open A",
    wrongPw.status !== 200 || wrongPw.data?.success !== true,
    `${wrongPw.status}`,
  );
  const unA = await vaultFetch(port, "/dev/unlock-with-password", {
    method: "POST",
    body: { password: pwA },
  });
  record(
    "A's password opens A",
    unA.status === 200 && unA.data?.agent_pub_key === agentA,
    `${unA.status} ${unA.data?.error || ""}`,
  );
  record(
    "conductor ready after switch to A",
    await waitConductorReady(port, 120),
  );
  {
    const secs = await waitCellsReady(port, 300);
    record(
      "cells ready after the switch back to A (a returning identity) (budget 300 s)",
      secs >= 0,
      `${secs} s`,
    );
  }
  st = await status();
  record(
    "/status: active_identity = A, epoch +2",
    st.active_identity === agentA && Number(st.identity_epoch) === e0 + 2,
    JSON.stringify({
      active: st.active_identity === agentA,
      epoch: st.identity_epoch,
    }),
  );
  const dsA = await devStatus();
  record(
    "activity narrates the switch (identity_switched)",
    (dsA.activity || []).includes("identity_switched"),
    JSON.stringify((dsA.activity || []).slice(0, 4)),
  );

  // 6. One agent, one identity: X cannot link under A; Y can.
  const lxA = await link(X);
  record(
    "X asks to link under A -> 409 agent_linked_elsewhere, naming B",
    lxA.status === 409 &&
      lxA.data?.error === "agent_linked_elsewhere" &&
      /Matrix B/.test(lxA.data?.description || ""),
    `${lxA.status} ${lxA.data?.error} ${lxA.data?.description || ""}`,
  );
  const lyA = await link(Y);
  record(
    "a different agent Y links under A (many agents to one identity is fine)",
    lyA.status === 200 && lyA.data?.vault_agent_pub_key === agentA,
    `${lyA.status} ${lyA.data?.error || ""}`,
  );
  const lsXA = await linkStatus(X);
  record(
    "link lists are per identity: X is not linked under A",
    lsXA.status === 200 &&
      !(lsXA.data?.linked === true || lsXA.data?.state === "linked"),
    `${lsXA.status} ${JSON.stringify(lsXA.data)}`,
  );

  {
    const told = await guess(ONLY_B, agentB);
    record(
      "an app linked under B, while A is unlocked and B is still on this device, is told at once",
      told.status === 409 && told.data?.error === "identity_mismatch",
      `${told.status} ${told.data?.error}`,
    );
  }

  // 7. Back to B: the epoch keeps counting; B still holds X.
  await vaultFetch(port, "/dev/lock", { method: "POST" });
  await vaultFetch(port, "/dev/select-identity", {
    method: "POST",
    body: { key: keyB },
  });
  const unB = await vaultFetch(port, "/dev/unlock-with-password", {
    method: "POST",
    body: { password: pwB },
  });
  record(
    "B's password opens B again",
    unB.status === 200 && unB.data?.agent_pub_key === agentB,
    `${unB.status}`,
  );
  record(
    "conductor ready after switch back to B",
    await waitConductorReady(port, 120),
  );
  {
    const secs = await waitCellsReady(port, 300);
    record(
      "cells ready after the switch back to B (budget 300 s)",
      secs >= 0,
      `${secs} s`,
    );
  }
  st = await status();
  record(
    "/status: active_identity = B, epoch +3 (A->B->A->B counted, never equal to a past value)",
    st.active_identity === agentB && Number(st.identity_epoch) === e0 + 3,
    JSON.stringify({ epoch: st.identity_epoch, want: e0 + 3 }),
  );
  const lsXB = await linkStatus(X);
  record(
    "X is still linked under B",
    lsXB.status === 200 &&
      (lsXB.data?.linked === true || lsXB.data?.state === "linked"),
  );
  const lsYB = await linkStatus(Y);
  record(
    "Y is not linked under B",
    lsYB.status === 200 &&
      !(lsYB.data?.linked === true || lsYB.data?.state === "linked"),
  );

  // 8. Claims: this instance lists its nonce; junk is refused; another instance never lists it.
  const nonce = crypto.randomBytes(16).toString("hex");
  const cl = await vaultFetch(port, "/dev/claim", {
    method: "POST",
    body: { url: `flowsta://claim/v1?nonce=${nonce}` },
  });
  st = await status();
  record(
    "flowsta://claim/v1?nonce= is recorded and listed in /status.claims",
    cl.status === 200 && Array.isArray(st.claims) && st.claims.includes(nonce),
    `${cl.status} claims=${JSON.stringify(st.claims)}`,
  );
  const badClaim = await vaultFetch(port, "/dev/claim", {
    method: "POST",
    body: { url: "flowsta://claim/v1?nonce=zzzz" },
  });
  const relayNotClaim = await vaultFetch(port, "/dev/claim", {
    method: "POST",
    body: { url: "flowsta://relay/v1?code=ABCD-EFGH" },
  });
  record(
    "a bad nonce and a relay URL are not claims",
    badClaim.status === 400 && relayNotClaim.status === 400,
    `${badClaim.status} ${relayNotClaim.status}`,
  );
  if (port2) {
    const st2 = await status(port2);
    record(
      "the second instance never lists the first instance's nonce",
      Array.isArray(st2.claims) && !st2.claims.includes(nonce),
      JSON.stringify(st2.claims),
    );
  } else {
    record(
      "claims isolation across instances skipped - set VAULT_MATRIX_RESTORE_PORT",
      true,
    );
  }

  // 8b. Two identities: removing the selected one selects the other (the
  // next launch lands on the picker, not an empty wizard); erasing the
  // device clears both.
  await vaultFetch(port, "/dev/lock", { method: "POST" });
  const rm = await vaultFetch(port, "/dev/reset", { method: "POST" });
  const afterRm = await ids();
  const stRm = await status();
  record(
    "remove the selected identity (B): one remains and A is selected, marker and all",
    rm.status === 200 &&
      rm.data?.remaining === 1 &&
      (afterRm.identities || []).length === 1 &&
      afterRm.identities?.[0]?.key === keyA &&
      afterRm.identities?.[0]?.active === true &&
      stRm.active_identity === agentA &&
      stRm.initialized === true &&
      stRm.unlocked === false,
    `${rm.status} remaining=${rm.data?.remaining} ids=${JSON.stringify((afterRm.identities || []).map((x) => [x.key, x.active]))} active=${stRm.active_identity === agentA}`,
  );
  // B is erased from this device. The app that was linked under B alone
  // is a caller with no history now: its guess is not answered at entry
  // (the same answer as for a key nobody holds).
  {
    const erased = await guess(ONLY_B, agentB);
    const nobody = await guess(ONLY_B, fakeAgentKey());
    record(
      "erased identity: its app is no longer told at entry, and a right guess reads as a wrong one",
      erased.status === 200 && sameAnswer(erased, nobody),
      `${erased.status} ${nobody.status}`,
    );
  }
  const unAgain = await vaultFetch(port, "/dev/unlock-with-password", {
    method: "POST",
    body: { password: pwA },
  });
  record(
    "A's password opens the remaining identity",
    unAgain.status === 200 && unAgain.data?.agent_pub_key === agentA,
    `${unAgain.status}`,
  );
  // And a request that needs consent is refused after it: the person
  // allows (the harness does), the Vault holds A, nothing is signed or stored.
  {
    const challenge = Buffer.from(
      `matrix-erased:${randomHash().slice(0, 16)}`,
      "utf8",
    ).toString("base64");
    const signed = await vaultFetch(port, "/authenticate", {
      method: "POST",
      origin: ONLY_B,
      body: {
        app_name: "Matrix Only B",
        reason: "erased identity",
        challenge,
        expected_identity: agentB,
      },
    });
    record(
      "erased identity: a sign-in for it is refused after consent, nothing signed",
      signed.status === 409 &&
        signed.data?.error === "identity_mismatch" &&
        !signed.data?.signature,
      `${signed.status} ${JSON.stringify(signed.data).slice(0, 140)}`,
    );
    const Z = fakeAgentKey();
    const linkZ = await vaultFetch(port, "/link-identity", {
      method: "POST",
      origin: ONLY_B,
      body: {
        app_name: "Matrix Only B",
        client_id: SWITCHER_CLIENT_ID,
        app_agent_pub_key: Z,
        expected_identity: agentB,
      },
    });
    const storedZ = await vaultFetch(
      port,
      `/link-status?app_agent_pub_key=${encodeURIComponent(Z)}`,
      { origin: null },
    );
    record(
      "erased identity: a link for it is refused after consent, nothing stored",
      linkZ.status === 409 &&
        linkZ.data?.error === "identity_mismatch" &&
        !(storedZ.data?.linked === true || storedZ.data?.state === "linked"),
      `${linkZ.status} ${linkZ.data?.error} stored=${JSON.stringify(storedZ.data).slice(0, 80)}`,
    );
  }
  // The lock comes while the unlock's conductor is still starting: that
  // start stops, and the erase leaves nothing behind.
  const rootA = afterRm.identities?.[0]?.root;
  await vaultFetch(port, "/dev/lock", { method: "POST" });
  const er = await vaultFetch(port, "/dev/erase-device", { method: "POST" });
  const afterEr = await ids();
  const stEr = await status();
  record(
    "erase everything: no identities on the device, /status reports none",
    er.status === 200 &&
      (afterEr.identities || []).length === 0 &&
      stEr.initialized === false &&
      !stEr.active_identity,
    `${er.status} ids=${(afterEr.identities || []).length} initialized=${stEr.initialized}`,
  );
  await new Promise((r) => setTimeout(r, 35_000));
  const devEr = await devStatus();
  const conductorEr = JSON.stringify(devEr.conductor);
  record(
    "35 s after the erase: no conductor came up, and A's folder is still gone",
    devEr.conductor?.status === "stopped" && !!rootA && !fs.existsSync(rootA),
    `conductor=${conductorEr} folder=${rootA && fs.existsSync(rootA) ? "back" : "gone"}`,
  );

  // 9. Reset -> restore B -> the email is checked against B, not the identity that was there before.
  if (!port2) {
    record(
      "reset -> restore -> email leg skipped - set VAULT_MATRIX_RESTORE_PORT to a second FRESH instance",
      true,
    );
    return;
  }
  const fresh2 = await status(port2);
  if (fresh2.initialized !== false) {
    record(
      "reset -> restore -> email leg skipped - second instance already holds an identity",
      true,
    );
    return;
  }
  const emailC = `matrix-sw-c-${stamp}@example.com`;
  const c = await vaultFetch(port2, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: pwA,
      email: emailC,
      display_name: "Matrix C",
    },
  });
  record(
    "second instance: C created",
    c.status === 200 && !!c.data?.agent_pub_key,
    `${c.status} ${c.data?.error || ""}`,
  );
  if (c.status !== 200) return;
  record("conductor ready after C", await waitConductorReady(port2, 120));
  // Warm the grant cache under C (the 2026-09-28 bug: a token issued for C confirmed B's email against C).
  await vaultFetch(port2, "/dev/confirm-email", {
    method: "POST",
    body: { api_url: API, email: emailC },
  });
  const rs = await vaultFetch(port2, "/dev/reset", { method: "POST" });
  const afterReset = await status(port2);
  record(
    "Reset Vault wipes the device: /status reports no identity",
    rs.status === 200 && afterReset.initialized === false,
    `${rs.status} ${JSON.stringify({ initialized: afterReset.initialized })}`,
  );
  const rb = await vaultFetch(port2, "/dev/setup-identity", {
    method: "POST",
    body: { api_url: API, password: pwB, phrase: phraseB, restore: true },
  });
  record(
    "restore B from its phrase on the reset device",
    rb.status === 200 && rb.data?.agent_pub_key === agentB,
    `${rb.status} ${rb.data?.error || ""} ${rb.data?.description || ""}`,
  );
  if (rb.status !== 200) return;
  record(
    "conductor ready after restoring B",
    await waitConductorReady(port2, 120),
  );
  await vaultFetch(port2, "/dev/lock", { method: "POST" });
  await vaultFetch(port2, "/dev/unlock", { method: "POST", body: {} });
  const wrongC = await vaultFetch(port2, "/dev/confirm-email", {
    method: "POST",
    body: { api_url: API, email: emailC },
  });
  if (
    wrongC.status !== 403 &&
    /rate_limited/.test(wrongC.data?.description || "")
  ) {
    record(
      "email refusal check skipped - staging grant limiter (rate_limited); wait 15 min and rerun the leg to cover it",
      true,
      `${wrongC.status}`,
    );
  } else {
    record(
      "the previous identity's email is refused for B (grant follows the identity, not the device)",
      wrongC.status === 403 && wrongC.data?.error === "email_mismatch",
      `${wrongC.status} ${wrongC.data?.error}`,
    );
  }
  const rightB = await vaultFetch(port2, "/dev/confirm-email", {
    method: "POST",
    body: { api_url: API, email: emailB.toUpperCase() },
  });
  const idB = (await vaultFetch(port2, "/dev/identity")).data || {};
  if (
    rightB.status !== 200 &&
    /rate_limited/.test(rightB.data?.description || "")
  ) {
    // The staging API's vault-grant limiter, not the Vault: several matrix
    // runs from one address in an hour trip it. The refusal above already
    // proved the grant is bound to the identity; the accept case passed on
    // the first run of the day.
    record(
      "B's own email confirm skipped - staging grant limiter (rate_limited); wait 15 min and rerun the leg to cover it",
      true,
      `${rightB.status}`,
    );
  } else {
    record(
      "B's own email is confirmed and stored on the restored device",
      rightB.status === 200 && idB.web_email === emailB,
      `${rightB.status} web_email=${idB.web_email}`,
    );
  }
  void phraseA;
}

// ───────────────────────── 1.6.0 devices leg ─────────────────────────
//
// One identity on two devices, end to end, through the dev harness's
// /dev/devices operations (the same functions the pages call). Two FRESH
// instances on the staging network. Regressions pinned here: the phrase
// door after a removal, a removal that holds when the removed device writes
// its record again, and a removed device that stays locked.

async function devicesLeg() {
  console.log("\n── Devices leg (one identity, two devices)");
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b) {
    record(
      "devices leg skipped - set VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT to two FRESH test instances",
      true,
    );
    return;
  }
  const op = async (port, body) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body })).data ||
    {};
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (fn, secs) => {
    const deadline = Date.now() + secs * 1000;
    while (Date.now() < deadline) {
      if (await fn().catch(() => false)) return true;
      await sleep(2000);
    }
    return false;
  };
  // Signing and reading signatures on a named instance.
  const signOn = async (port, fileHash) => {
    const sub = await vaultFetch(port, "/sign-document", {
      method: "POST",
      body: { ...signBody(fileHash), job: true },
    });
    if (sub.status !== 200 || !sub.data?.job_id)
      return {
        stage: "failed",
        error: `${sub.status} ${JSON.stringify(sub.data)}`,
      };
    let last = {};
    await until(async () => {
      last =
        (await vaultFetch(port, `/op-status/${sub.data.job_id}`)).data || {};
      return last.stage === "done" || last.stage === "failed";
    }, 300);
    return last;
  };
  const sigsOn = async (port) =>
    (await vaultFetch(port, "/signatures")).data?.signatures || [];
  const hashSignedOnA = randomHash();
  const hashSignedOnB = randomHash();
  const pwA = `Matrix-dev-a-${randomHash().slice(0, 10)}!`;
  const pwB = `Matrix-dev-b-${randomHash().slice(0, 10)}!`;

  for (const port of [a, b]) {
    const st = await vaultFetch(port, "/status");
    if (st.data?.initialized !== false) {
      record(
        `devices leg skipped - the instance on ${port} already holds an identity`,
        true,
      );
      return;
    }
  }

  // 1. A creates the identity.
  const created = await vaultFetch(a, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: pwA,
      email: `matrix-devices-${Date.now()}@example.com`,
      display_name: "Matrix Devices",
    },
  });
  record(
    "A: identity created",
    created.status === 200 && !!created.data?.phrase,
    `${created.status} ${created.data?.description || ""}`,
  );
  if (created.status !== 200) return;
  const phrase = created.data.phrase;
  record(
    "A: its records answer",
    await until(
      async () => Array.isArray((await op(a, { op: "list" })).devices),
      240,
    ),
  );
  const standingA = await op(a, { op: "standing" });
  record(
    "A: registered with the account, enrollment key in force from the start",
    standingA.standing?.device === "registered" &&
      standingA.standing?.enrollment === "in_force",
    JSON.stringify(standingA.standing),
  );
  const stA = await op(a, { op: "status" });
  record(
    "A: the first device has a key of its own, unless the run makes it the old way",
    stA.own_conductor_key === !process.env.VAULT_TEST_FIRST_AS_IDENTITY_KEY &&
      stA.joined_existing === false,
    JSON.stringify({ own: stA.own_conductor_key, joined: stA.joined_existing }),
  );
  await op(a, { op: "write", text: "from A, before B" });
  await op(a, {
    op: "connect",
    client_id: "matrix_app",
    app_name: "Matrix App",
  });
  await vaultFetch(a, "/dev/remember-origin", {
    method: "POST",
    body: { origin: "https://remembered.example" },
  });
  await op(a, {
    op: "backup",
    client_id: "matrix_app",
    label: "recovery",
    text: "A recovery v1",
  });
  const oldPicture = "data:image/svg+xml;base64,PHN2Zy8+";
  const signedA = await signOn(a, hashSignedOnA);
  record(
    "A: signs a file",
    signedA.stage === "done" && !!signedA.result?.action_hash,
    JSON.stringify(signedA).slice(0, 200),
  );
  record(
    "A: lists its signature",
    await until(
      async () => (await sigsOn(a)).some((x) => x.file_hash === hashSignedOnA),
      60,
    ),
  );
  record(
    "A: a round says what it holds",
    (await op(a, { op: "round" })).round === "done",
  );
  // After A's first round: a 1.6.1 A writes its own identicon in that round
  // when its list has not seen this record yet, and the newer version wins
  // (mixed leg, 10-27). Written now, this is the newest and has no device.
  // Both carry whole seconds: in the round's second they tie, and the hash
  // decides (gate 11-03), so the next second.
  await sleep(1100);
  record(
    "A: holds a picture record written before devices were named",
    !!(await op(a, { op: "old-picture", picture: oldPicture })).action_hash,
  );

  // 2. B joins with a code. A cancelled code is refused at once.
  const cancelled = (await op(b, { op: "pair-begin", password: pwB })).code;
  await op(b, { op: "pair-cancel" });
  const refused = await vaultFetch(a, "/dev/devices", {
    method: "POST",
    body: { op: "pair-claim", code: cancelled },
  });
  record(
    "a cancelled code is not found",
    refused.status === 400 &&
      /code_not_found/.test(refused.data?.description || ""),
    JSON.stringify(refused.data),
  );
  const code = (await op(b, { op: "pair-begin", password: pwB })).code;
  record(
    "B: shows a code in three groups",
    /^[A-Z]{4}-[A-Z]{4}-[A-Z]{4}$/.test(code || ""),
    code,
  );
  const claim = await op(a, {
    op: "pair-claim",
    code: (code || "").toLowerCase().replace(/-/g, " "),
  });
  record(
    "A: the typed code (lower case, spaces) names the new device",
    !!claim.intro?.install_id && !!claim.intro?.name,
    JSON.stringify(claim),
  );
  // While B starts, commands that find its conductor down ask for it to be
  // started too. One start wins; what follows a start still happens.
  let hammering = true;
  const hammer = (async () => {
    while (hammering) {
      await op(b, { op: "watchdog" }).catch(() => {});
      await sleep(150);
    }
  })();
  record(
    "A: approves",
    (await op(a, { op: "pair-approve" })).approved === true,
  );
  record(
    "B: holds the identity",
    await until(
      async () => (await op(b, { op: "status" })).unlocked === true,
      60,
    ),
  );
  // The Overview's "Your private data is on its way" card follows this
  // flag alone (10-27: it stayed for good when it also waited on the
  // email). The joining device is being set up from the moment it holds
  // the identity; the first device never is.
  const setupOf = async (port) =>
    (await vaultFetch(port, "/dev/status")).data?.setup || {};
  record(
    "B: reads as being set up from the moment it joins (the card shows)",
    (await setupOf(b)).pending === true,
    JSON.stringify(await setupOf(b)),
  );
  // A 1.6.1 first device has no `setup` field: never true is the rule.
  record(
    "A: the first device never reads as being set up (no card)",
    (await setupOf(a)).pending !== true && (await setupOf(a)).joined !== true,
    JSON.stringify(await setupOf(a)),
  );
  record(
    "B: its conductor comes up once, under competing starts",
    await until(
      async () => (await op(b, { op: "status" })).conductor?.status === "ready",
      180,
    ),
  );
  await sleep(5000);
  hammering = false;
  await hammer;
  record(
    "B: the conductor is still the one that started",
    (await op(b, { op: "status" })).conductor?.status === "ready",
  );
  const stB = await op(b, { op: "status" });
  record(
    "B: same identity, its own conductor key, joined",
    stB.agent_pub_key === stA.agent_pub_key &&
      stB.own_conductor_key === true &&
      stB.joined_existing === true,
    JSON.stringify(stB),
  );
  record(
    "B: registered with the account (approved by A)",
    await until(
      async () =>
        (await op(b, { op: "standing" })).standing?.device === "registered",
      90,
    ),
  );
  // 1.7.0 lines on a pair. Both on 1.7.0 (born here): 0.7 only on both, A's
  // enrollment key published. Mixed (VAULT_MATRIX_MIXED=1, A on 1.6.1): B
  // runs both lines - it moved its own records to 0.7 and keeps 0.6 while
  // its sibling is on it.
  {
    const mixed = process.env.VAULT_MATRIX_MIXED === "1";
    const linesB = await linesOf(b);
    const devB = await devOf(b);
    if (mixed) {
      // B joined on 0.7 (restored there) and hears nobody there (A is on
      // 1.6.1): its devices rounds hold the wanted 0.6 line for up to 5
      // minutes after the unlock while its records might still arrive on
      // 0.7, then attach it (~6 min: the hold, the next round, ~20 s for the
      // 0.6 start), then the carry each round. The attach writes the marker.
      const both = await until(
        async () =>
          (await linesOf(b))["holochain-0.6"] === "serving" &&
          (await linesOf(b))["holochain-0.7"] === "serving",
        480,
      );
      record(
        "mixed: B (1.7.0) attaches the 0.6 line and serves BOTH beside a 1.6.1 sibling",
        both,
        JSON.stringify(await linesOf(b)),
      );
      await until(
        async () => (await devOf(b)).move?.marker?.line_06_needed === true,
        30,
      );
      const mB = (await devOf(b)).move || {};
      record(
        "mixed: B runs on 0.7 (restored there) and its marker says the 0.6 line is needed",
        mB.moved === true && mB.marker?.line_06_needed === true,
        JSON.stringify(mB.marker || null),
      );
      record(
        "mixed: a carry pass ran on B (A's records reach 0.7 through B's 0.6 line)",
        await until(
          async () => ((await devOf(b)).move?.last_pass?.private_06 || 0) > 0,
          240,
        ),
        JSON.stringify((await devOf(b)).move?.last_pass || null).slice(0, 200),
      );
      void linesB;
    } else {
      const linesA = await linesOf(a);
      record(
        "both on 1.7.0: 0.7 serving and 0.6 off on A and B",
        linesA["holochain-0.7"] === "serving" &&
          linesA["holochain-0.6"] === "off" &&
          linesB["holochain-0.7"] === "serving" &&
          linesB["holochain-0.6"] === "off",
        JSON.stringify({ a: linesA, b: linesB }),
      );
      const devA = await devOf(a);
      record(
        "markers: A born here, B joined (restored) - neither needs a 0.6 line",
        devA.move?.marker?.born === true &&
          devB.move?.marker?.born === false &&
          devB.move?.marker?.restored === true &&
          devA.move?.marker?.line_06_needed === false &&
          devB.move?.marker?.line_06_needed === false,
        JSON.stringify({ a: devA.move?.marker, b: devB.move?.marker }),
      );
      record(
        "A's enrollment key published on the identity network it writes on (1.6 for an identity made on this version)",
        await until(
          async () => (await devOf(a)).enrollment_07 === "published",
          480,
        ),
        `enrollment_07=${(await devOf(a)).enrollment_07}`,
      );
    }
  }
  const installB = stB.install_id;

  // 3. Records, devices, connections, backups reach B.
  record(
    "B: A's record arrives",
    await until(
      async () =>
        ((await op(b, { op: "notes" })).notes || []).some(
          (n) => n.text === "from A, before B",
        ),
      240,
    ),
  );
  // Real records only: a joined device lists itself as "being set up" before its own record exists.
  const written = async (x) =>
    ((await op(x, { op: "list" })).devices || []).filter(
      (d) => d.state !== "this_device_setting_up",
    ).length;
  if (process.env.VAULT_MATRIX_MIXED === "1") {
    // B's device record goes to the 0.6 line too while that line runs, so A
    // (1.6.1) lists B as a device needing the update; private records and
    // signatures flow 0.6 → 0.7 only.
    record(
      "mixed: both list two devices (B's record reaches A through the 0.6 line)",
      await until(
        async () => (await written(a)) === 2 && (await written(b)) === 2,
        360,
      ),
      `A ${await written(a)}, B ${await written(b)}`,
    );
  } else {
    record(
      "both list two devices",
      await until(
        async () => (await written(a)) === 2 && (await written(b)) === 2,
        180,
      ),
    );
  }
  // Its round says it has everything (records matched, or the profile seen,
  // or - with no sibling heard - ten minutes): the card leaves.
  record(
    "B: stops reading as being set up once its round has everything (the card leaves)",
    await until(
      async () => (await setupOf(b)).pending === false,
      process.env.VAULT_MATRIX_MIXED === "1" ? 600 : 300,
    ),
    JSON.stringify(await setupOf(b)),
  );
  record(
    "B: lists itself without being asked to run a round",
    ((await op(b, { op: "list" })).devices || []).some(
      (d) => d.state === "this_device",
    ),
  );
  // Signatures belong to the identity: made on either device, listed on both.
  record(
    "B: lists the signature made on A before it joined",
    await until(
      async () => (await sigsOn(b)).some((x) => x.file_hash === hashSignedOnA),
      300,
    ),
  );
  const signedB = await signOn(b, hashSignedOnB);
  record(
    "B: the added device signs a file",
    signedB.stage === "done" && !!signedB.result?.action_hash,
    JSON.stringify(signedB).slice(0, 200),
  );
  record(
    "B: lists both signatures",
    await until(async () => {
      const l = await sigsOn(b);
      return (
        l.some((x) => x.file_hash === hashSignedOnA) &&
        l.some((x) => x.file_hash === hashSignedOnB)
      );
    }, 120),
  );
  // One row per original on the list apps read: a carried record appears
  // once however many devices carried it (Team Flowsta, beta13: three).
  const oneRowPerOriginal = (l) => {
    const seen = new Set();
    return l.every(
      (x) =>
        !x.original_action_hash ||
        (!seen.has(x.original_action_hash) && seen.add(x.original_action_hash)),
    );
  };
  record(
    "B: no two rows name the same original",
    oneRowPerOriginal(await sigsOn(b)),
    JSON.stringify(
      (await sigsOn(b)).map((x) => [
        x.action_hash?.slice(0, 8),
        x.original_action_hash?.slice(0, 8) || null,
      ]),
    ),
  );
  // An older sibling on the 0.7 line (VAULT_MATRIX_OLD_A) holds signing
  // v1.5 only; B writes to v1.6, so A lists B's signature after it updates.
  const oldA = process.env.VAULT_MATRIX_OLD_A === "1";
  if (process.env.VAULT_MATRIX_MIXED === "1")
    record(
      "mixed: A (1.6.1) does not see B's 0.7 signature until it updates - by design",
      true,
    );
  else if (oldA)
    record(
      "older sibling: A (signing v1.5 only) does not list B's v1.6 signature until it updates - by design",
      true,
    );
  else
    record(
      "A: lists the signature made on B",
      await until(
        async () =>
          (await sigsOn(a)).some((x) => x.file_hash === hashSignedOnB),
        300,
      ),
    );
  const countA = (await sigsOn(a)).length,
    countB = (await sigsOn(b)).length;
  if (process.env.VAULT_MATRIX_MIXED === "1")
    record(
      "mixed: B lists both signatures, A (1.6.1) its own only",
      countA === 1 && countB === 2,
      `A ${countA}, B ${countB}`,
    );
  else if (oldA)
    record(
      "older sibling: B lists both signatures, A its own only",
      countA === 1 && countB === 2,
      `A ${countA}, B ${countB}`,
    );
  else
    record(
      "both list the identity's two signatures and nothing else",
      countA === 2 && countB === 2,
      `A ${countA}, B ${countB}`,
    );
  await op(b, { op: "round" });
  const connB = await op(b, { op: "connections" });
  record(
    "B: the picture written before devices were named arrives",
    await until(async () => {
      await op(b, { op: "round" });
      return (await op(b, { op: "status" })).profile_picture === oldPicture;
    }, 120),
  );
  record(
    "B: the remembered site carried over; the app is NOT connected here",
    (connB.sites || []).includes("https://remembered.example") &&
      !(connB.apps || []).includes("matrix_app"),
    JSON.stringify(connB),
  );
  record(
    "B: knows the app is used on A, so a link here says so",
    (connB.elsewhere || []).includes("matrix_app"),
    JSON.stringify(connB.elsewhere),
  );
  const heldB = await until(
    async () => {
      await op(b, { op: "round" });
      return (
        (await op(b, { op: "backups", client_id: "matrix_app" })).held || []
      ).some((h) => h.from && h.opens_as === "A recovery v1");
    },
    process.env.VAULT_MATRIX_MIXED === "1" ? 360 : 120,
  );
  record("B: holds and opens a copy of A's app backup", heldB);
  // 3b. 1.6.1: an app secret is the SAME on both devices of the identity
  // (through the real route, from a linked origin), and a named device's
  // backup copy can be read as such.
  const APP_ORIGIN_MD = "https://matrix-app.example";
  await op(a, {
    op: "connect",
    client_id: "matrix_app",
    app_name: "Matrix App",
    origin: APP_ORIGIN_MD,
  });
  await op(b, {
    op: "connect",
    client_id: "matrix_app",
    app_name: "Matrix App",
    origin: APP_ORIGIN_MD,
  });
  const secretOn = (port, label, origin = APP_ORIGIN_MD) =>
    vaultFetch(port, "/app-secret", {
      method: "POST",
      body: { label },
      origin,
    });
  const sA = await secretOn(a, "network");
  const sB = await secretOn(b, "network");
  record(
    "A: derives an app secret for a linked app",
    sA.status === 200 && /^[0-9a-f]{64}$/.test(sA.data?.secret_hex || ""),
    JSON.stringify(sA.data),
  );
  record(
    "B: derives the SAME secret for the same app and label",
    sB.status === 200 && sB.data?.secret_hex === sA.data?.secret_hex,
    `${sB.status}`,
  );
  record(
    "another label is another secret",
    (await secretOn(a, "data")).data?.secret_hex !== sA.data?.secret_hex,
  );
  record(
    "an unlinked origin gets no secret",
    (await secretOn(a, "network", "https://evil.example")).status === 403,
  );
  record(
    "a bad label is refused",
    (await secretOn(a, "has space")).status === 400,
  );
  const installA = stA.install_id;
  const named = await vaultFetch(b, "/backup/retrieve", {
    method: "POST",
    origin: APP_ORIGIN_MD,
    body: {
      client_id: "matrix_app",
      label: "recovery",
      across: "devices",
      device: installA,
    },
  });
  const namedText =
    typeof named.data?.data === "string"
      ? Buffer.from(named.data.data, "hex").toString("utf8")
      : "";
  record(
    "B: reads A's copy by naming the device",
    named.status === 200 &&
      named.data?.from_device === installA &&
      namedText === "A recovery v1",
    `${named.status} ${JSON.stringify(named.data).slice(0, 160)}`,
  );
  const listB = await vaultFetch(b, "/backup/list", { origin: APP_ORIGIN_MD });
  const heldA = (listB.data?.other_devices || []).find(
    (d) => d.device === installA,
  );
  record(
    "B: the list names A's device and its network generation",
    !!heldA &&
      typeof heldA.name === "string" &&
      heldA.name.length > 0 &&
      heldA.generation ===
        (process.env.VAULT_MATRIX_MIXED === "1"
          ? "holochain-0.6"
          : "holochain-0.7"),
    JSON.stringify(heldA),
  );
  const unknownDev = await vaultFetch(b, "/backup/retrieve", {
    method: "POST",
    origin: APP_ORIGIN_MD,
    body: {
      client_id: "matrix_app",
      label: "recovery",
      across: "devices",
      device: "no-such-device",
    },
  });
  record(
    "an unknown device is not found",
    unknownDev.status === 404 && unknownDev.data?.error === "backup_not_found",
    `${unknownDev.status}`,
  );
  // A removal reaches the other device too: a delete wakes the devices loop
  // the way a save does (10-29; before, it waited for the next pass). From a
  // 1.6.1 A (mixed) it crosses through B's 0.6 line and its carry, so slower.
  {
    const label = "to-delete";
    const copyOnB = async () =>
      (
        await vaultFetch(b, "/backup/retrieve", {
          method: "POST",
          origin: APP_ORIGIN_MD,
          body: {
            client_id: "matrix_app",
            label,
            across: "devices",
            device: installA,
          },
        })
      ).status === 200;
    await op(a, {
      op: "backup",
      client_id: "matrix_app",
      label,
      text: "A, about to be deleted",
    });
    record("B: gets A's new backup", await until(copyOnB, 300));
    const del = await op(a, {
      op: "backup-delete",
      client_id: "matrix_app",
      label,
    });
    const t0 = Date.now();
    const gone = await until(async () => !(await copyOnB()), 300);
    record(
      "B: drops its copy once A deletes the backup",
      del.deleted === true && gone,
      `${del.deleted === true ? "deleted" : JSON.stringify(del)}; ${Math.round((Date.now() - t0) / 1000)} s`,
    );
    console.log(
      `   a removal on A reached B in ${Math.round((Date.now() - t0) / 1000)} s`,
    );
  }
  const actB = (await vaultFetch(b, "/dev/status")).data?.activity || [];
  record(
    'B: is not told that the devices already there were "added"',
    !actB.includes("device_added_elsewhere"),
    JSON.stringify(actB),
  );
  const actA = (await vaultFetch(a, "/dev/status")).data?.activity || [];
  record(
    "A: logs that it added B, not that B was added elsewhere",
    actA.includes("device_added") && !actA.includes("device_added_elsewhere"),
    JSON.stringify(actA),
  );

  // 4. Disconnect applies on every device.
  await op(b, {
    op: "connect",
    client_id: "matrix_app",
    app_name: "Matrix App",
  });
  await op(b, { op: "round" });
  await op(a, { op: "disconnect", client_id: "matrix_app" });
  await op(a, { op: "round" });
  record(
    "a Disconnect on A disconnects the app on B",
    await until(async () => {
      await op(b, { op: "round" });
      return !((await op(b, { op: "connections" })).apps || []).includes(
        "matrix_app",
      );
    }, 120),
  );

  // 4b. The app's own unlink (`/revoke-identity`, no dialog) on A reaches
  // B too: the connection goes there, with the email shared with the app.
  {
    await op(a, {
      op: "connect",
      client_id: "matrix_unlinker",
      app_name: "Matrix Unlinker",
      origin: "https://unlinker-matrix.example",
      app_agent_pub_key: "matrix-unlinker-key",
      give_email_grant: true,
    });
    await op(b, {
      op: "connect",
      client_id: "matrix_unlinker",
      app_name: "Matrix Unlinker",
      give_email_grant: true,
    });
    await op(a, { op: "round" });
    await op(b, { op: "round" });
    const before = await op(b, { op: "connections" });
    const own = await vaultFetch(a, "/revoke-identity", {
      method: "POST",
      origin: "https://unlinker-matrix.example",
      body: {
        app_name: "Matrix Unlinker",
        app_agent_pub_key: "matrix-unlinker-key",
      },
    });
    // A Vault from before 1.8.0 (A on a mixed run) answers `success` and has no `removed` field.
    const saidRemoved =
      own.data?.removed === true ||
      (process.env.VAULT_MATRIX_MIXED === "1" && own.data?.success === true);
    record(
      "A: an app's own unlink removes its link",
      own.status === 200 &&
        saidRemoved &&
        !((await op(a, { op: "connections" })).apps || []).includes(
          "matrix_unlinker",
        ),
      `${own.status} ${JSON.stringify(own.data)}`,
    );
    await op(a, { op: "round" });
    const reached = await until(async () => {
      await op(b, { op: "round" });
      return !((await op(b, { op: "connections" })).apps || []).includes(
        "matrix_unlinker",
      );
    }, 180);
    const after = await op(b, { op: "connections" });
    record(
      "B: the app's own unlink on A disconnects it here",
      (before.apps || []).includes("matrix_unlinker") && reached,
      JSON.stringify(after.apps),
    );
    record(
      "B: the email shared with that app stops here too",
      (before.email_grants || []).includes("matrix_unlinker") &&
        !(after.email_grants || []).includes("matrix_unlinker"),
      `${JSON.stringify(before.email_grants)} -> ${JSON.stringify(after.email_grants)}`,
    );
    record(
      "B: its activity says the app was disconnected on another device",
      ((await vaultFetch(b, "/dev/status")).data?.activity || []).includes(
        "app_unlinked_elsewhere",
      ),
      JSON.stringify(
        ((await vaultFetch(b, "/dev/status")).data?.activity || []).slice(0, 5),
      ),
    );
  }

  // 5. Locked but still syncing. The app is connected again first (4 above
  // disconnected it on both): its backups are what 5b passes.
  await op(a, {
    op: "connect",
    client_id: "matrix_app",
    app_name: "Matrix App",
    origin: APP_ORIGIN_MD,
  });
  await op(b, {
    op: "connect",
    client_id: "matrix_app",
    app_name: "Matrix App",
    origin: APP_ORIGIN_MD,
  });
  await op(a, { op: "round" });
  await op(b, { op: "round" });
  await op(a, { op: "earlier-web-key", key: "uhCAkHARNESS" });
  await op(a, { op: "lock" });
  const lockedA = await op(a, { op: "status" });
  record(
    "A locked: the earlier web key is forgotten",
    lockedA.earlier_web_key == null,
    JSON.stringify(lockedA.earlier_web_key),
  );
  record(
    "A locked: still syncing, conductor up",
    lockedA.unlocked === false &&
      lockedA.syncing_while_locked === true &&
      lockedA.conductor?.status === "ready",
    JSON.stringify(lockedA),
  );
  const refusedRead = await vaultFetch(a, "/dev/devices", {
    method: "POST",
    body: { op: "notes" },
  });
  record(
    "A locked: reads are refused",
    refusedRead.status === 400 &&
      /vault_locked/.test(refusedRead.data?.description || ""),
  );
  await op(b, { op: "write", text: "from B, while A was locked" });
  await sleep(15000);
  // 5b. App backups keep passing while a Vault is locked and still syncing
  // (1.8.0). Not on a mixed run: a Vault from before it writes no open list.
  if (
    process.env.VAULT_MATRIX_MIXED !== "1" &&
    process.env.VAULT_MATRIX_OLD_A !== "1"
  ) {
    const copyOn = async (port, label, device) => {
      const r = await vaultFetch(port, "/backup/retrieve", {
        method: "POST",
        origin: APP_ORIGIN_MD,
        body: { client_id: "matrix_app", label, across: "devices", device },
      });
      return r.status === 200
        ? Buffer.from(r.data?.data || "", "hex").toString("utf8")
        : null;
    };
    const stLocked = await vaultFetch(a, "/status", { origin: APP_ORIGIN_MD });
    record(
      "A locked: /status tells the linked app it is still syncing",
      stLocked.data?.unlocked === false &&
        stLocked.data?.syncing_while_locked === true,
      JSON.stringify(stLocked.data).slice(0, 160),
    );
    const listLocked = await vaultFetch(a, "/backup/list", {
      origin: APP_ORIGIN_MD,
    });
    record(
      "A locked: /backup/list answers",
      listLocked.status === 200 && Array.isArray(listLocked.data?.apps),
      `${listLocked.status} ${JSON.stringify(listLocked.data).slice(0, 160)}`,
    );
    const devsLocked = await vaultFetch(a, "/devices", {
      origin: APP_ORIGIN_MD,
    });
    record(
      "A locked: /devices answers from the last unlocked round, and says so",
      devsLocked.status === 200 &&
        devsLocked.data?.locked === true &&
        (devsLocked.data?.devices || []).some((d) => d.device === installB) &&
        devsLocked.data?.as_of > 0,
      `${devsLocked.status} ${JSON.stringify(devsLocked.data).slice(0, 200)}`,
    );
    // B (unlocked) makes a backup: A, locked, fetches it.
    let t = Date.now();
    await op(b, {
      op: "backup",
      client_id: "matrix_app",
      label: "while-a-locked",
      text: "from B, A locked",
    });
    record(
      "A locked: gets B's new app backup",
      await until(
        async () =>
          (await copyOn(a, "while-a-locked", installB)) === "from B, A locked",
        420,
      ),
      `${Math.round((Date.now() - t) / 1000)} s`,
    );
    console.log(
      `   a backup made on B reached locked A in ${Math.round((Date.now() - t) / 1000)} s`,
    );
    const listLocked2 = await vaultFetch(a, "/backup/list", {
      origin: APP_ORIGIN_MD,
    });
    const fromB = (listLocked2.data?.other_devices || []).find(
      (d) => d.device === installB,
    );
    record(
      "A locked: its list names B's device and the copy it fetched while locked",
      !!fromB &&
        typeof fromB.name === "string" &&
        fromB.name.length > 0 &&
        (fromB.backups || []).some((x) => x.label === "while-a-locked"),
      JSON.stringify(fromB).slice(0, 200),
    );
    // An app on A stores a backup in the locked Vault: B gets it.
    t = Date.now();
    const savedLocked = await op(a, {
      op: "backup",
      client_id: "matrix_app",
      label: "made-on-locked-a",
      text: "from locked A",
    });
    record(
      "A locked: an app backup is stored",
      savedLocked.saved === "made-on-locked-a",
      JSON.stringify(savedLocked),
    );
    record(
      "B: gets the backup stored in A's locked Vault",
      await until(
        async () =>
          (await copyOn(b, "made-on-locked-a", installA)) === "from locked A",
        420,
      ),
      `${Math.round((Date.now() - t) / 1000)} s`,
    );
    console.log(
      `   a backup stored in locked A reached B in ${Math.round((Date.now() - t) / 1000)} s`,
    );
    // Both locked.
    await op(b, { op: "lock" });
    const bLocked = await op(b, { op: "status" });
    record(
      "B locked too: still syncing",
      bLocked.unlocked === false && bLocked.syncing_while_locked === true,
      JSON.stringify(bLocked).slice(0, 160),
    );
    t = Date.now();
    await op(a, {
      op: "backup",
      client_id: "matrix_app",
      label: "both-locked",
      text: "from A, both locked",
    });
    record(
      "both locked: a backup stored on A reaches B",
      await until(
        async () =>
          (await copyOn(b, "both-locked", installA)) === "from A, both locked",
        420,
      ),
      `${Math.round((Date.now() - t) / 1000)} s`,
    );
    console.log(
      `   with both locked a backup crossed in ${Math.round((Date.now() - t) / 1000)} s`,
    );
    const unlockedB = await vaultFetch(b, "/dev/unlock", { method: "POST" });
    record("B unlocks again", unlockedB.status === 200, `${unlockedB.status}`);
  }
  const t0 = Date.now();
  const unlocked = await vaultFetch(a, "/dev/unlock", { method: "POST" });
  record(
    "A unlocks onto the running conductor",
    unlocked.status === 200 &&
      (await op(a, { op: "status" })).conductor?.status === "ready",
    `${Date.now() - t0} ms`,
  );
  record(
    "A unlocked: the earlier web key is its own (none), not a leftover",
    (await op(a, { op: "status" })).earlier_web_key == null,
  );
  // B's private records are mirrored to the 0.6 line while a sibling is on
  // it, so A (1.6.1) holds them too (a reset of B then recovers them).
  record(
    "A: B's record written while it was locked is there",
    await until(
      async () =>
        ((await op(a, { op: "notes" })).notes || []).some(
          (n) => n.text === "from B, while A was locked",
        ),
      process.env.VAULT_MATRIX_MIXED === "1" ? 240 : 60,
    ),
  );

  // 5c. An older Vault beside this one (A on 1.7.0, B here): nothing that
  // works today breaks. While B is locked, backups do not cross (A writes
  // and reads the sealed list only, which a locked Vault cannot); once B is
  // unlocked they cross both ways.
  if (process.env.VAULT_MATRIX_OLD_A === "1") {
    const copyOn = async (port, label, device) => {
      const r = await vaultFetch(port, "/backup/retrieve", {
        method: "POST",
        origin: APP_ORIGIN_MD,
        body: { client_id: "matrix_app", label, across: "devices", device },
      });
      return r.status === 200
        ? Buffer.from(r.data?.data || "", "hex").toString("utf8")
        : null;
    };
    await op(b, { op: "lock" });
    const bSt = await vaultFetch(b, "/status", { origin: APP_ORIGIN_MD });
    record(
      "older sibling: B locked says it is still syncing",
      bSt.data?.syncing_while_locked === true,
      JSON.stringify(bSt.data).slice(0, 140),
    );
    await op(a, {
      op: "backup",
      client_id: "matrix_app",
      label: "old-a-while-b-locked",
      text: "from A (older), B locked",
    });
    await op(b, {
      op: "backup",
      client_id: "matrix_app",
      label: "b-locked-beside-old-a",
      text: "from locked B, A older",
    });
    for (let i = 0; i < 3; i++) {
      await op(a, { op: "round" });
      await sleep(50000);
    }
    const aRound = await op(a, { op: "list" });
    record(
      "older sibling: A keeps listing its devices while B is locked",
      (aRound.devices || []).length >= 2,
      JSON.stringify((aRound.devices || []).map((d) => d.state)),
    );
    console.log(
      `   while B was locked: B has A's new backup: ${(await copyOn(b, "old-a-while-b-locked", installA)) !== null}; A has B's: ${(await copyOn(a, "b-locked-beside-old-a", installB)) !== null} (neither is expected to)`,
    );
    const un = await vaultFetch(b, "/dev/unlock", { method: "POST" });
    record("older sibling: B unlocks", un.status === 200, `${un.status}`);
    let t = Date.now();
    record(
      "older sibling: after B unlocks, A gets the backup B stored while locked",
      await until(async () => {
        await op(a, { op: "round" });
        return (
          (await copyOn(a, "b-locked-beside-old-a", installB)) ===
          "from locked B, A older"
        );
      }, 420),
      `${Math.round((Date.now() - t) / 1000)} s`,
    );
    t = Date.now();
    record(
      "older sibling: after B unlocks, B gets the backup A made meanwhile",
      await until(async () => {
        await op(b, { op: "round" });
        return (
          (await copyOn(b, "old-a-while-b-locked", installA)) ===
          "from A (older), B locked"
        );
      }, 420),
      `${Math.round((Date.now() - t) / 1000)} s`,
    );
  }

  // 6. Remove. The removal holds even after the removed device's own round.
  // B is locked and still syncing when it is removed (1.8.0): it fetches
  // nothing more from then on, and A hands it nothing.
  const lockedRemoval = process.env.VAULT_MATRIX_MIXED !== "1";
  if (lockedRemoval) await op(b, { op: "lock" });
  const removed = await op(a, { op: "remove", install_id: installB });
  record("A: removes B", removed.removed === true, JSON.stringify(removed));
  if (lockedRemoval) {
    await op(a, {
      op: "backup",
      client_id: "matrix_app",
      label: "after-removal",
      text: "made after B was removed",
    });
    await op(a, { op: "round" });
    // Four locked rounds on B (one a minute), and A's own rounds between.
    await sleep(250000);
    const got = await vaultFetch(b, "/backup/retrieve", {
      method: "POST",
      origin: APP_ORIGIN_MD,
      body: {
        client_id: "matrix_app",
        label: "after-removal",
        across: "devices",
        device: installA,
      },
    });
    record(
      "B, removed while locked: does not get a backup made after its removal",
      got.status !== 200,
      `${got.status}`,
    );
    const unlockedB2 = await vaultFetch(b, "/dev/unlock", { method: "POST" });
    record(
      "B unlocks (to stand down)",
      unlockedB2.status === 200 ||
        /device_removed/.test(JSON.stringify(unlockedB2.data || {})),
      `${unlockedB2.status} ${JSON.stringify(unlockedB2.data || {}).slice(0, 120)}`,
    );
  }
  const rowB = async () =>
    ((await op(a, { op: "list" })).devices || []).find(
      (d) => d.install_id === installB,
    );
  record("A: B reads as removed", (await rowB())?.state === "removed");
  await op(b, { op: "round" }); // B's routine round: it may refresh its record before it has heard
  await sleep(20000);
  await op(a, { op: "round" });
  record(
    "A: B still reads as removed after B wrote its record again",
    (await rowB())?.state === "removed",
    JSON.stringify(await rowB()),
  );
  const stood = await until(async () => {
    await op(b, { op: "round" }).catch(() => {});
    return (await op(b, { op: "status" })).removed === true;
  }, 240);
  record(
    "B: stands down (locked, conductor stopped)",
    stood && (await op(b, { op: "status" })).unlocked === false,
  );
  const tryUnlock = await vaultFetch(b, "/dev/unlock-with-password", {
    method: "POST",
    body: { password: pwB },
  });
  record(
    "B: the password does not unlock a removed device",
    tryUnlock.status !== 200 &&
      /device_removed/.test(JSON.stringify(tryUnlock.data || {})),
    JSON.stringify(tryUnlock.data),
  );

  // 7. The phrase door after a removal.
  const reset = await vaultFetch(b, "/dev/reset", { method: "POST" });
  record("B: its copy is removed", reset.status === 200);
  const door = await vaultFetch(b, "/dev/devices", {
    method: "POST",
    body: { op: "phrase-door", phrase, password: pwB },
  });
  record(
    "B: the recovery phrase adds it back although the account has removed a device",
    door.status === 200 && door.data?.agent_pub_key === stA.agent_pub_key,
    JSON.stringify(door.data),
  );
  record(
    "B: registered with the account again",
    await until(
      async () =>
        (await op(b, { op: "standing" })).standing?.device === "registered",
      120,
    ),
  );
  // On a mixed pair both notes come back through the 0.6 line: A's own, and
  // B's earlier note that B mirrored to 0.6 before the reset (A held it).
  record(
    "B: its records arrive again",
    await until(
      async () => ((await op(b, { op: "notes" })).notes || []).length >= 2,
      process.env.VAULT_MATRIX_MIXED === "1" ? 720 : 300,
    ),
  );
  // Restored from the phrase (the 10-27 Billz path): being set up at
  // first, done once its round has everything, so that card leaves too.
  record(
    "B: restored from the phrase, it stops reading as being set up once its round has everything",
    (await setupOf(b)).joined === true &&
      (await until(
        async () => (await setupOf(b)).pending === false,
        process.env.VAULT_MATRIX_MIXED === "1" ? 720 : 420,
      )),
    JSON.stringify(await setupOf(b)),
  );
  record(
    "A: lists B again as ONE device, not removed",
    await until(async () => {
      await op(a, { op: "round" });
      const rows = ((await op(a, { op: "list" })).devices || []).filter(
        (d) => d.install_id === installB,
      );
      return rows.length === 1 && rows[0].state !== "removed";
    }, 300),
  );
  record(
    "A: is told a device was added elsewhere",
    await until(async () => {
      await op(a, { op: "round" });
      return (
        (await vaultFetch(a, "/dev/status")).data?.activity || []
      ).includes("device_added_elsewhere");
    }, 120),
  );
  // Beside an older sibling nothing else holds signing v1.6, and A's v1.5
  // signature is a network read on a cold conductor: allow it ten minutes.
  // Otherwise five: a device added back reads its signatures from the
  // network on a conductor minutes old (11-16: the list came at 120 s).
  record(
    "B: after the phrase re-add, still no two rows name the same original",
    await until(
      async () =>
        (await sigsOn(b)).length > 0 && oneRowPerOriginal(await sigsOn(b)),
      process.env.VAULT_MATRIX_OLD_A === "1" ? 600 : 300,
    ),
    JSON.stringify(
      (await sigsOn(b)).map((x) => [
        x.action_hash?.slice(0, 8),
        x.original_action_hash?.slice(0, 8) || null,
      ]),
    ),
  );
}

// ───────────────────────── main ─────────────────────────

/** Staging leaves an address that presents the test key out of its rate
 * limits for two hours, so the legs can run back to back. The key comes
 * from VAULT_MATRIX_TEST_KEY or ~/.config/flowsta/staging-test-key; with
 * neither, the limits apply as they do to anyone. Never sent to production. */
// The 0.7 conductor's own log files under an instance's identity (current
// and the one rotated before it), for counting what the conductor said.
const REFUSED = "too many SQL variables";
async function conductorLogs07(port) {
  const root = (await devOf(port)).identity_root || "";
  const dirs = [`${root}/conductor-07`];
  try {
    for (const id of fs.readdirSync(`${root}/identities`))
      dirs.push(`${root}/identities/${id}/conductor-07`);
  } catch {
    /* partitioned root */
  }
  const files = [];
  for (const d of dirs)
    for (const f of ["holochain-stderr.log", "holochain-stderr.previous.log"])
      if (fs.existsSync(`${d}/${f}`)) files.push(`${d}/${f}`);
  return files;
}
function countInLogs(files, needle) {
  if (!files.length) return -1;
  return files.reduce((n, f) => {
    try {
      return n + fs.readFileSync(f, "utf8").split(needle).length - 1;
    } catch {
      return n;
    }
  }, 0);
}

// The bulk leg (10-28, Eric's Mac short of ten backups): a Holochain 0.7.1
// conductor checks which offered ops it already holds in ONE query that
// binds every op id three times, so a gossip batch of more than ~10.9k ids
// passes SQLite's bound-variable limit and the receiving conductor drops the
// exchange ("too many SQL variables"). Each record is ~6 ops, so 2,500
// records written before a second device joins is past it. The two devices
// then never finish a sync, their storage arcs on the private network stay
// empty and publish has no target either: nothing written on one device
// reaches the other. B must hold every record, neither conductor may drop a
// batch, and a record written after the backlog must arrive too.
async function bulkLeg() {
  console.log("\n── Bulk leg (an identity past one gossip batch)");
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b) {
    record(
      "bulk leg skipped - set VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT to two FRESH test instances",
      true,
    );
    return;
  }
  const N = Number(process.env.VAULT_MATRIX_BULK_RECORDS || 2500);
  const waitMin = Number(process.env.VAULT_MATRIX_BULK_WAIT_MIN || 45);
  const op = async (port, body) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body })).data ||
    {};
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (fn, secs) => {
    const deadline = Date.now() + secs * 1000;
    while (Date.now() < deadline) {
      if (await fn().catch(() => false)) return true;
      await sleep(2000);
    }
    return false;
  };
  const notesOn = async (port) =>
    (await vaultFetch(port, "/dev/sealed")).data?.counts_by_entry_type
      ?.harness_note || 0;
  const setupOf = async (port) =>
    (await vaultFetch(port, "/dev/status")).data?.setup || {};
  const pwA = `Matrix-bulk-a-${randomHash().slice(0, 10)}!`;
  const pwB = `Matrix-bulk-b-${randomHash().slice(0, 10)}!`;

  for (const port of [a, b]) {
    const st = await vaultFetch(port, "/status");
    if (st.data?.initialized !== false) {
      record(
        `bulk leg skipped - the instance on ${port} already holds an identity`,
        true,
      );
      return;
    }
  }

  // 1. A creates the identity and writes the backlog.
  const created = await vaultFetch(a, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: pwA,
      email: `matrix-bulk-${Date.now()}@example.com`,
      display_name: "Matrix Bulk",
    },
  });
  record(
    "A: identity created",
    created.status === 200 && !!created.data?.phrase,
    `${created.status} ${created.data?.description || ""}`,
  );
  if (created.status !== 200) return;
  record(
    "A: its records answer",
    await until(
      async () => Array.isArray((await op(a, { op: "list" })).devices),
      240,
    ),
  );
  // ~7 writes a second: in requests of 250, each well inside fetch's 300 s.
  const writeStarted = Date.now();
  let written = 0;
  let writeFailed = null;
  while (written < N && !writeFailed) {
    const part = await op(a, {
      op: "write-many",
      count: Math.min(250, N - written),
      text: `bulk ${written}`,
    });
    written += part.written || 0;
    writeFailed = part.failed || (part.written ? null : "nothing written");
  }
  record(
    `A: writes ${N} records`,
    written === N,
    `${written} in ${((Date.now() - writeStarted) / 60000).toFixed(1)} min${writeFailed ? `; ${writeFailed}` : ""}`,
  );
  record(
    `A: lists all ${N}`,
    await until(async () => (await notesOn(a)) >= N, 300),
    `${await notesOn(a)}`,
  );

  // 2. B joins with a code.
  const code = (await op(b, { op: "pair-begin", password: pwB })).code;
  const claim = await op(a, { op: "pair-claim", code });
  record(
    "A: the code names the new device",
    !!claim.intro?.install_id,
    JSON.stringify(claim).slice(0, 200),
  );
  record(
    "A: approves",
    (await op(a, { op: "pair-approve" })).approved === true,
  );
  record(
    "B: holds the identity",
    await until(
      async () => (await op(b, { op: "status" })).unlocked === true,
      60,
    ),
  );
  record(
    "B: its conductor comes up",
    await until(
      async () => (await op(b, { op: "status" })).conductor?.status === "ready",
      180,
    ),
  );
  const logA = await conductorLogs07(a);
  const logB = await conductorLogs07(b);

  // 3. The backlog reaches B.
  const started = Date.now();
  let held = 0;
  let printed = 0;
  while (Date.now() - started < waitMin * 60000) {
    held = await notesOn(b).catch(() => held);
    if (held >= N) break;
    if (Date.now() - printed > 60000) {
      console.log(
        `   ${((Date.now() - started) / 60000).toFixed(0)} min: B holds ${held}/${N}; batches dropped A ${countInLogs(logA, REFUSED)}, B ${countInLogs(logB, REFUSED)}`,
      );
      printed = Date.now();
    }
    await sleep(10000);
  }
  const mins = ((Date.now() - started) / 60000).toFixed(1);
  console.log(`   catch-up: ${held}/${N} in ${mins} min`);
  record(
    `B: holds all ${N} of A's records`,
    held >= N,
    `${held}/${N} after ${mins} min`,
  );
  record(
    `neither conductor dropped a gossip batch ("${REFUSED}")`,
    countInLogs(logA, REFUSED) === 0 && countInLogs(logB, REFUSED) === 0,
    `A ${countInLogs(logA, REFUSED)}, B ${countInLogs(logB, REFUSED)}`,
  );

  // 4. After the backlog: a new record arrives, and B stops being set up.
  await op(a, { op: "write", text: "from A, after the backlog" });
  record(
    "B: a record A writes after the backlog arrives",
    await until(
      async () =>
        ((await op(b, { op: "notes" })).notes || []).some(
          (n) => n.text === "from A, after the backlog",
        ),
      600,
    ),
  );
  record(
    "B: stops reading as being set up (the card leaves)",
    await until(async () => (await setupOf(b)).pending === false, 600),
    JSON.stringify(await setupOf(b)),
  );
}

// The bulk MOVE leg (10-28): Eric's case exactly. Two devices on 1.6.1 share
// an identity of N records on 0.6 (no such limit there); both update to
// 1.7.0 at once, so each carries all N to the new 0.7 private network
// itself, in one burst (~6 ops a record, new hashes per device). Each then
// lacks thousands of ops the other holds, in both directions - the shape
// that never recovered on Eric's two devices (one direction alone does, the
// bulk leg). After both moved, a record written on either device must reach
// the other, and neither 0.7 conductor may drop a gossip batch.
// Driven by scripts/matrix-bulk-move.sh (1.6.1 build for -before, 1.7.0 after).
async function bulkMoveLeg(stage) {
  console.log(`\n── Bulk move leg (${stage})`);
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b) {
    record(
      "bulk move leg skipped - set VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT",
      true,
    );
    return;
  }
  const N = Number(process.env.VAULT_MATRIX_BULK_RECORDS || 2500);
  const waitMin = Number(process.env.VAULT_MATRIX_BULK_WAIT_MIN || 45);
  const stateFile =
    process.env.VAULT_MATRIX_MOVE_STATE ||
    "/tmp/vault-matrix-bulk-move-state.json";
  const op = async (port, body) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body })).data ||
    {};
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (fn, secs) => {
    const deadline = Date.now() + secs * 1000;
    while (Date.now() < deadline) {
      if (await fn().catch(() => false)) return true;
      await new Promise((r) => setTimeout(r, 5000));
    }
    return false;
  };
  const notes = async (port) => (await op(port, { op: "notes" })).notes || [];
  const has = async (port, text) =>
    (await notes(port)).some((n) => n.text === text);

  if (stage === "bulk-move-before") {
    for (const port of [a, b]) {
      const st = await vaultFetch(port, "/status");
      if (st.data?.initialized !== false) {
        record(
          `bulk move leg skipped - the instance on ${port} already holds an identity`,
          true,
        );
        return;
      }
    }
    const pwA = `Matrix-bmove-a-${randomHash().slice(0, 10)}!`;
    const pwB = `Matrix-bmove-b-${randomHash().slice(0, 10)}!`;
    // Staging answered one registration with a 500 that a retry a minute
    // later did not repeat (10-28): one retry, said in the log. Registration
    // is not what this leg tests.
    const setup = () =>
      vaultFetch(a, "/dev/setup-identity", {
        method: "POST",
        body: {
          api_url: API,
          password: pwA,
          email: `matrix-bmove-${Date.now()}@example.com`,
          display_name: "Matrix Bulk Move",
        },
      });
    let created = await setup();
    if (created.status === 500) {
      console.log(
        `   setup-identity answered 500 (${created.data?.description || ""}); one retry in 20 s`,
      );
      await sleep(20000);
      created = await setup();
    }
    record(
      "1.6.1 A: identity created",
      created.status === 200,
      `${created.status} ${created.data?.description || ""}`,
    );
    if (created.status !== 200) return;
    record(
      "1.6.1 A: its records answer",
      await until(
        async () => Array.isArray((await op(a, { op: "list" })).devices),
        240,
      ),
    );
    // 1.6.1 has no write-many: one write per request.
    const t0 = Date.now();
    let written = 0;
    for (let i = 0; i < N; i++) {
      const w = await op(a, { op: "write", text: `bulk ${i}` });
      if (!w.action_hash) break;
      written++;
      if (written % 500 === 0)
        console.log(
          `   A wrote ${written}/${N} (${((Date.now() - t0) / 60000).toFixed(1)} min)`,
        );
    }
    record(
      `1.6.1 A: writes ${N} records on 0.6`,
      written === N,
      `${written} in ${((Date.now() - t0) / 60000).toFixed(1)} min`,
    );
    const code = (await op(b, { op: "pair-begin", password: pwB })).code;
    const claim = await op(a, { op: "pair-claim", code });
    record(
      "1.6.1 A: the code names the new device",
      !!claim.intro?.install_id,
      JSON.stringify(claim).slice(0, 160),
    );
    record(
      "1.6.1 A: approves",
      (await op(a, { op: "pair-approve" })).approved === true,
    );
    record(
      "1.6.1 B: holds the identity",
      await until(
        async () => (await op(b, { op: "status" })).unlocked === true,
        90,
      ),
    );
    const t1 = Date.now();
    record(
      `1.6.1 B: holds all ${N} records on 0.6`,
      await until(async () => (await notes(b)).length >= N, 1200),
      `${(await notes(b)).length} after ${((Date.now() - t1) / 60000).toFixed(1)} min`,
    );
    record(
      "1.6.1: both list two devices",
      await until(
        async () =>
          ((await op(a, { op: "list" })).devices || []).length >= 2 &&
          ((await op(b, { op: "list" })).devices || []).length >= 2,
        300,
      ),
    );
    fs.writeFileSync(stateFile, JSON.stringify({ pwA, pwB }, null, 2));
    record(`state written to ${stateFile}`, true);
    return;
  }

  // bulk-move-after: both on 1.7.0, opened at the same time.
  const saved = JSON.parse(fs.readFileSync(stateFile, "utf8"));
  // One after the other: two test instances on one box pick conductor
  // ports from the same list, and two unlocks in the same second chose the
  // same port (10-28; one Vault per machine never does). Each device moves
  // on its own unlock, so both still carry their own copies.
  const ua = await vaultFetch(a, "/dev/unlock-with-password", {
    method: "POST",
    body: { password: saved.pwA },
  });
  const readyA = await waitConductorReady(a, 240);
  const ub = await vaultFetch(b, "/dev/unlock-with-password", {
    method: "POST",
    body: { password: saved.pwB },
  });
  const readyB = await waitConductorReady(b, 240);
  record(
    "1.7.0: both unlock with their 1.6.1 passwords",
    ua.status === 200 && ub.status === 200,
    `${ua.status} ${ub.status}`,
  );
  record(
    "1.7.0: both conductors ready",
    readyA && readyB,
    `A ${readyA}, B ${readyB}`,
  );
  const t0 = Date.now();
  const moved = await until(
    async () =>
      (await devOf(a)).move?.moved === true &&
      (await devOf(b)).move?.moved === true,
    stage === "bulk-move-after" ? 900 : 120,
  );
  const passOf = async (port) =>
    JSON.stringify((await devOf(port)).move?.last_pass || null).slice(0, 160);
  record(
    stage === "bulk-move-after"
      ? "1.7.0: BOTH devices moved, each carrying the records itself"
      : "1.7.0: both still moved after the restart",
    moved,
    `${((Date.now() - t0) / 60000).toFixed(1)} min; A ${await passOf(a)}; B ${await passOf(b)}`,
  );
  const logA = await conductorLogs07(a);
  const logB = await conductorLogs07(b);
  if (stage === "bulk-move-retired") {
    // The household settled: both devices' records say 0.7, so neither
    // starts the 0.6 line - nothing written now can cross on 0.6 (in the
    // -after stage a write is mirrored to 0.6 and the other device's
    // catch-up carries it, which hides the 0.7 network; Eric's devices had
    // retired 0.6 when their records stopped crossing).
    const linesA = await linesOf(a);
    const linesB = await linesOf(b);
    // At least one side must have 0.6 off for the crossings to prove the 0.7
    // network: a record reaches a device with no 0.6 line only on 0.7, and a
    // device with no 0.6 line writes to 0.7 only. (On 10-28 A re-attached 0.6
    // at this start while B did not; both crossings still went on 0.7.)
    console.log(
      `   lines: A ${JSON.stringify(linesA)}, B ${JSON.stringify(linesB)}`,
    );
    const off =
      linesA["holochain-0.6"] === "off" || linesB["holochain-0.6"] === "off";
    record(
      "settled: 0.6 off on at least one device, 0.7 serving on both",
      off &&
        linesA["holochain-0.7"] === "serving" &&
        linesB["holochain-0.7"] === "serving",
      JSON.stringify({ a: linesA, b: linesB }),
    );
    if (linesA["holochain-0.6"] !== "off" && linesB["holochain-0.6"] !== "off")
      console.log(
        "   both devices run 0.6: the crossings below do not prove the 0.7 network",
      );
  }
  // Written after both moved: in the -retired stage they can only travel on the 0.7 network.
  const tag =
    stage === "bulk-move-retired"
      ? "after the 0.6 line retired"
      : "after the move";
  // Checked and retried: right after a restart a write can be refused while
  // the cells come up, and an unchecked refusal reads as "never arrived"
  // (the 10-28 green run: neither stage-three write existed on its own device).
  const writeOn = async (port, text) => {
    let last = {};
    const deadline = Date.now() + 180_000;
    while (Date.now() < deadline) {
      last = await vaultFetch(port, "/dev/devices", {
        method: "POST",
        body: { op: "write", text },
      });
      if (last.data?.action_hash) return last.data.action_hash;
      await new Promise((r) => setTimeout(r, 5000));
    }
    return `refused: ${last.status} ${JSON.stringify(last.data).slice(0, 160)}`;
  };
  const wroteA = await writeOn(a, `from A, ${tag}`);
  const wroteB = await writeOn(b, `from B, ${tag}`);
  record(
    `A: writes a record ${tag}`,
    !String(wroteA).startsWith("refused"),
    String(wroteA).slice(0, 80),
  );
  record(
    `B: writes a record ${tag}`,
    !String(wroteB).startsWith("refused"),
    String(wroteB).slice(0, 80),
  );
  record(
    `A: holds its own record ${tag}`,
    await until(async () => has(a, `from A, ${tag}`), 60),
  );
  record(
    `B: holds its own record ${tag}`,
    await until(async () => has(b, `from B, ${tag}`), 60),
  );
  const t1 = Date.now();
  let aToB = false;
  let bToA = false;
  let printed = 0;
  while (Date.now() - t1 < waitMin * 60000 && !(aToB && bToA)) {
    aToB = aToB || (await has(b, `from A, ${tag}`).catch(() => false));
    bToA = bToA || (await has(a, `from B, ${tag}`).catch(() => false));
    if (Date.now() - printed > 60000) {
      console.log(
        `   ${((Date.now() - t1) / 60000).toFixed(0)} min: A->B ${aToB}, B->A ${bToA}; batches dropped A ${countInLogs(logA, REFUSED)}, B ${countInLogs(logB, REFUSED)}; no peer for a publish A ${countInLogs(logA, "NoPeersForLocation")}, B ${countInLogs(logB, "NoPeersForLocation")}`,
      );
      printed = Date.now();
    }
    if (!(aToB && bToA)) await sleep(15000);
  }
  const mins = ((Date.now() - t1) / 60000).toFixed(1);
  console.log(`   ${tag}: A->B ${aToB}, B->A ${bToA} in ${mins} min`);
  record(`B: a record A writes ${tag} arrives`, aToB, `${mins} min`);
  record(`A: a record B writes ${tag} arrives`, bToA, `${mins} min`);
  if (stage === "bulk-move-after") {
    // Said, not asserted: the restart that follows is what retires 0.6 (the
    // -retired stage checks the lines); the markers still said true here on
    // the 10-28 runs.
    console.log(
      `   markers line_06_needed: A ${(await devOf(a)).move?.marker?.line_06_needed}, B ${(await devOf(b)).move?.marker?.line_06_needed}`,
    );
  }
  record(
    `neither 0.7 conductor dropped a gossip batch ("${REFUSED}")`,
    countInLogs(logA, REFUSED) === 0 && countInLogs(logB, REFUSED) === 0,
    `A ${countInLogs(logA, REFUSED)}, B ${countInLogs(logB, REFUSED)}`,
  );
}

async function askForRateLimitExemption() {
  if (!/staging/.test(API)) return;
  let key = process.env.VAULT_MATRIX_TEST_KEY || "";
  if (!key) {
    try {
      key = (await import("node:fs"))
        .readFileSync(
          `${process.env.HOME}/.config/flowsta/staging-test-key`,
          "utf8",
        )
        .trim();
    } catch {
      /* none */
    }
  }
  if (!key) {
    console.log("No staging test key: the rate limits apply.");
    return;
  }
  // The Vaults may reach the API over IPv4 or IPv6: ask from both.
  const https = await import("node:https");
  const ask = (family) =>
    new Promise((done) => {
      const req = https.request(
        `${API}/api/v1/test/rate-limit-exemption`,
        {
          method: "POST",
          family,
          headers: { "x-flowsta-test-key": key, "content-length": 0 },
          timeout: 15000,
        },
        (res) => {
          let body = "";
          res.on("data", (c) => {
            body += c;
          });
          res.on("end", () => {
            let until = null;
            try {
              until = JSON.parse(body).exempt_until;
            } catch {
              /* not JSON */
            }
            done({ status: res.statusCode, until });
          });
        },
      );
      req.on("error", () => done({ status: null }));
      req.on("timeout", () => {
        req.destroy();
        done({ status: null });
      });
      req.end();
    });
  for (const family of [4, 6]) {
    const r = await ask(family);
    console.log(
      r.status === 200
        ? `IPv${family}: left out of the staging rate limits until ${r.until}`
        : `IPv${family}: no exemption (${r.status ?? "unreachable"}) - the limits apply on that route.`,
    );
  }
}

/** Two installs of one identity whose conductors run as the SAME key: what
 *  two Vaults set up by phrase on 1.5.0 or earlier are since both updated
 *  (a device had no key of its own before 1.6.0, and an update gives it
 *  none). Made here with a throwaway identity, never the fixture: instance A
 *  creates it (a created identity runs as its phrase key); a fresh instance B
 *  is given the same phrase through /dev/setup-legacy-vault, which asks the
 *  API nothing. Each then holds its own 0.7 chain under the one key.
 *  The checks say what a person needs to hold true; the lines marked "seen"
 *  record what the two conductors did, whatever it was.
 *  Env: VAULT_MATRIX_PORT (A), VAULT_MATRIX_RESTORE_PORT (B), both FRESH. */
async function sameKeyLeg() {
  console.log(
    "\n── Two installs on one key (set up by phrase before a device had a key of its own)",
  );
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b) {
    record(
      "same-key leg skipped - set VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT to two FRESH instances",
      false,
    );
    return;
  }
  const op = async (port, body) => {
    const r = await vaultFetch(port, "/dev/devices", { method: "POST", body });
    return r.status === 200
      ? r.data || {}
      : { failed: `${r.status} ${r.data?.description || r.data?.error || ""}` };
  };
  const until = async (fn, secs, every = 5000) => {
    const end = Date.now() + secs * 1000;
    while (Date.now() < end) {
      try {
        if (await fn()) return true;
      } catch {
        /* not yet */
      }
      await new Promise((r) => setTimeout(r, every));
    }
    return false;
  };
  const signOn = async (port, what) => {
    PORT = port;
    const hash = randomHash();
    try {
      const job = await runJob(
        "/sign-document",
        signBody(hash, { comment: what }),
        { timeoutMs: 6 * 60 * 1000 },
      );
      return {
        hash,
        ok: job.final?.stage === "done",
        detail: JSON.stringify(job.final || {}).slice(0, 240),
      };
    } catch (e) {
      return { hash, ok: false, detail: String(e).slice(0, 240) };
    }
  };
  const signaturesOn = async (port) =>
    ((await vaultFetch(port, "/signatures")).data?.signatures || []).map(
      (x) => x.file_hash,
    );
  const notesOn = async (port) =>
    ((await op(port, { op: "notes" })).notes || []).map((n) => n.text);
  const chains = async (port) =>
    Object.fromEntries(
      ((await op(port, { op: "chains-07" })).apps || []).map((x) => [x.app, x]),
    );
  /** For each 0.7 app both hold: how far each chain goes and the seqs where the two differ. */
  const compare = (ca, cb) =>
    Object.keys(ca)
      .filter((id) => cb[id])
      .map((id) => {
        const rows = (x) =>
          Object.fromEntries(
            (x.cells?.[0]?.actions || [])
              .filter((r) => r.hash)
              .map((r) => [r.seq, r.hash]),
          );
        const [ra, rb] = [rows(ca[id]), rows(cb[id])];
        const seqs = [...new Set([...Object.keys(ra), ...Object.keys(rb)])]
          .map(Number)
          .sort((x, y) => x - y);
        const differ = seqs.filter((q) => ra[q] && rb[q] && ra[q] !== rb[q]);
        return {
          app: id.replace(/@.*$/, ""),
          same_agent: ca[id].agent === cb[id].agent,
          a_len: Object.keys(ra).length,
          b_len: Object.keys(rb).length,
          differ_from_seq: differ.length ? differ[0] : null,
          differing: differ.length,
        };
      });

  // A: created here. A created identity's conductor runs as its phrase key.
  const [pwA, pwB] = [
    `Matrix-same-A-${randomHash().slice(0, 10)}!`,
    `Matrix-same-B-${randomHash().slice(0, 10)}!`,
  ];
  const created = await vaultFetch(a, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: pwA,
      email: `same-key-${Date.now()}@example.com`,
      display_name: "Same key",
    },
  });
  const phrase = created.data?.phrase || "";
  record(
    "A: creates a throwaway identity",
    created.status === 200 && phrase.split(/\s+/).length === 24,
    `${created.status} ${created.data?.error || ""}`,
  );
  if (phrase.split(/\s+/).length !== 24) return;
  record(
    "A: conductor and cells ready",
    (await waitConductorReady(a, 240)) && (await waitCellsReady(a, 300)) >= 0,
  );
  const stA = await op(a, { op: "status" });
  record(
    "A: its conductor runs as the identity's phrase key (no key of its own)",
    stA.own_conductor_key === false,
    JSON.stringify({ own: stA.own_conductor_key, agent: stA.agent_pub_key }),
  );
  // VAULT_MATRIX_SAME_KEY_V16=1: A signs only once its writes go to signing
  // v1.6, so its signature is one the DNA cannot carry as a copy and the
  // device signs again with its own key after the change (board V11).
  if (process.env.VAULT_MATRIX_SAME_KEY_V16)
    record(
      "A: its signing writes go to v1.6 before it signs",
      await until(
        async () => (await op(a, { op: "v16-release" })).switched === true,
        600,
      ),
    );
  // VAULT_MATRIX_SAME_KEY_V17=1 (instances started with VAULT_TEST_HOLD_V17=1):
  // the move to signing v1.7 is held, so both sign on v1.6 as the identity's
  // key. The first to take a key of its own does it BEFORE its move to v1.7,
  // the other AFTER its move.
  const V17 = !!process.env.VAULT_MATRIX_SAME_KEY_V17;
  const signingLines = async (port) => op(port, { op: "signing-lines" });
  if (V17)
    record(
      "A: writes on signing v1.6 with the move to v1.7 held",
      (await until(
        async () => (await op(a, { op: "v16-release" })).switched === true,
        900,
        10_000,
      )) && (await signingLines(a)).v17 === false,
      JSON.stringify(await signingLines(a)),
    );
  const signA1 = await signOn(a, "A, alone");
  record(
    "A: signs a file while it is the only install",
    signA1.ok,
    signA1.detail,
  );
  const wroteA1 = await op(a, { op: "write", text: "from A, alone" });
  record(
    "A: writes a private record",
    !!wroteA1.action_hash,
    JSON.stringify(wroteA1).slice(0, 200),
  );
  await new Promise((r) => setTimeout(r, 20_000));

  // B: the same phrase, as a Vault set up before 1.6.0 holds it.
  const legacy = await vaultFetch(b, "/dev/setup-legacy-vault", {
    method: "POST",
    body: { phrase, password: pwB, keep_device_hosted: true },
  });
  record(
    "B: a second install from the same phrase",
    legacy.status === 200,
    `${legacy.status} ${legacy.data?.error || ""} ${legacy.data?.description || ""}`,
  );
  if (legacy.status !== 200) return;
  record(
    "B: conductor and cells ready",
    (await waitConductorReady(b, 300)) && (await waitCellsReady(b, 300)) >= 0,
  );
  const stB = await op(b, { op: "status" });
  if (V17)
    record(
      "B: writes on signing v1.6 with the move to v1.7 held",
      (await until(
        async () => (await op(b, { op: "v16-release" })).switched === true,
        900,
        10_000,
      )) && (await signingLines(b)).v17 === false,
      JSON.stringify(await signingLines(b)),
    );
  record(
    "B: runs as the same key, with none of its own",
    stB.own_conductor_key === false &&
      !!stB.agent_pub_key &&
      stB.agent_pub_key === stA.agent_pub_key,
    JSON.stringify({
      own: stB.own_conductor_key,
      a: stA.agent_pub_key,
      b: stB.agent_pub_key,
    }),
  );
  const before = compare(await chains(a), await chains(b));
  console.log(`  seen, as B came up: ${JSON.stringify(before)}`);
  record(
    "seen: both conductors hold a chain for each 0.7 app under the one key",
    before.length > 0 &&
      before.every((x) => x.same_agent && x.a_len > 0 && x.b_len > 0),
    JSON.stringify(before),
  );

  // What a person with two such computers needs to hold true.
  const signB = await signOn(b, "B, the second install");
  record("B: signs a file", signB.ok, signB.detail);
  const wroteB = await op(b, {
    op: "write",
    text: "from B, the second install",
  });
  record(
    "B: writes a private record",
    !!wroteB.action_hash,
    JSON.stringify(wroteB).slice(0, 200),
  );
  // (No third signature: a free identity has two a period, and A and B
  // share one identity.)
  const wroteA2 = await op(a, { op: "write", text: "from A, with B up" });
  record(
    "A: still writes a private record with B up",
    !!wroteA2.action_hash,
    JSON.stringify(wroteA2).slice(0, 200),
  );
  // Under one key each conductor keeps its own chain: private records do not
  // cross, and a signature may or may not (both did on the morning of 11-13,
  // neither that afternoon).
  await new Promise((r) => setTimeout(r, 180_000));
  console.log(
    `  seen, 3 min on: B lists A's signature: ${(await signaturesOn(b)).includes(signA1.hash)}; A lists B's: ${(await signaturesOn(a)).includes(signB.hash)}`,
  );
  const [apart_a, apart_b] = [await notesOn(a), await notesOn(b)];
  console.log(
    `  seen, 3 min on: A holds ${JSON.stringify(apart_a)}; B holds ${JSON.stringify(apart_b)}`,
  );
  const after = compare(await chains(a), await chains(b));
  console.log(`  seen, before the fix: ${JSON.stringify(after)}`);

  // Each install's keeper reads the rendezvous once a minute: the other
  // conductor's note for our agent, signed after ours, twice (a note is
  // signed again about every 15 minutes).
  const sameKey = async (port) => await op(port, { op: "same-key" });
  const t0 = Date.now();
  let first = 0;
  await until(
    async () => {
      for (const port of [a, b]) {
        if ((await sameKey(port)).status?.elsewhere === true) {
          first = port;
          return true;
        }
      }
      return false;
    },
    50 * 60,
    20_000,
  );
  record(
    "one install sees that another runs as its key",
    first !== 0,
    `${first === a ? "A" : first === b ? "B" : "neither"} after ${Math.round((Date.now() - t0) / 1000)} s; A ${JSON.stringify(await sameKey(a))} B ${JSON.stringify(await sameKey(b))}`,
  );
  if (!first) return;
  const [x, y, nx, ny] = first === a ? [a, b, "A", "B"] : [b, a, "B", "A"];
  const [mine, theirs] =
    first === a
      ? [["from A, alone", "from A, with B up"], ["from B, the second install"]]
      : [
          ["from B, the second install"],
          ["from A, alone", "from A, with B up"],
        ];

  // The button: this install takes a key of its own and carries its records.
  const t1 = Date.now();
  // What the page tells the person while a line is restarting ("still
  // starting, try again in a minute"): the leg tries again as they would.
  const askOwnKey = async (inst) => {
    for (let i = 0; ; i++) {
      const r = await op(inst, { op: "own-key" });
      if (i >= 15 || !/not_ready|already_running/.test(String(r.failed ?? "")))
        return { ...r, tries: i + 1 };
      await new Promise((res) => setTimeout(res, 20_000));
    }
  };
  const own = await askOwnKey(x);
  record(
    `${nx}: is given a key of its own`,
    typeof own.carried === "number" && own.carried > 0,
    `${JSON.stringify(own).slice(0, 240)} in ${Math.round((Date.now() - t1) / 1000)} s`,
  );
  if (typeof own.carried !== "number") return;
  record(
    `${nx}: conductor and cells ready under the new key`,
    (await waitConductorReady(x, 300)) && (await waitCellsReady(x, 300)) >= 0,
  );
  const stX = await op(x, { op: "status" });
  record(
    `${nx}: runs as a key of its own, the same identity`,
    stX.own_conductor_key === true && stX.agent_pub_key === stA.agent_pub_key,
    JSON.stringify({ own: stX.own_conductor_key, agent: stX.agent_pub_key }),
  );
  const stY = await op(y, { op: "status" });
  record(
    `${ny}: is as it was`,
    stY.own_conductor_key === false && stY.agent_pub_key === stA.agent_pub_key,
    JSON.stringify({ own: stY.own_conductor_key }),
  );
  record(
    `${nx}: holds the private records it wrote before (carried)`,
    await until(async () => {
      const n = await notesOn(x);
      return mine.every((t) => n.includes(t));
    }, 420),
    JSON.stringify(await notesOn(x)),
  );
  // Instances held on signing v1.5 (VAULT_TEST_HOLD_V16) move to v1.6 now, as
  // an updated Vault does by itself: the copies are read from there.
  await op(x, { op: "v16-release" });
  // Its move to v1.7 comes after its own key: it carries what it now holds
  // under that key.
  if (V17) {
    const tv = Date.now();
    record(
      `${nx}: took its own key first, then moves to signing v1.7`,
      await until(
        async () => (await op(x, { op: "v17-release" })).switched === true,
        1200,
        10_000,
      ),
      `${Math.round((Date.now() - tv) / 1000)} s ${JSON.stringify(await signingLines(x))}`,
    );
  }
  // The first carry waits for the new conductor's first network reads (minutes, cold).
  const t2 = Date.now();
  record(
    `${nx}: nothing is left to carry`,
    await until(async () => (await sameKey(x)).status?.carrying === false, 900),
    `${Math.round((Date.now() - t2) / 1000)} s; ${JSON.stringify((await sameKey(x)).status)}`,
  );
  record(
    `${nx}: holds ${ny}'s private records`,
    await until(async () => {
      const n = await notesOn(x);
      return theirs.every((t) => n.includes(t));
    }, 900),
    JSON.stringify(await notesOn(x)),
  );
  record(
    `${ny}: holds ${nx}'s private records`,
    await until(async () => {
      const n = await notesOn(y);
      return mine.every((t) => n.includes(t));
    }, 900),
    JSON.stringify(await notesOn(y)),
  );
  // And from here on, both ways.
  const newX = await op(x, {
    op: "write",
    text: `from ${nx}, its own device now`,
  });
  const newY = await op(y, {
    op: "write",
    text: `from ${ny}, after ${nx} changed`,
  });
  record(
    "both write a private record after the change",
    !!newX.action_hash && !!newY.action_hash,
    JSON.stringify({ x: newX, y: newY }).slice(0, 240),
  );
  record(
    `${ny}: holds what ${nx} wrote after`,
    await until(
      async () => (await notesOn(y)).includes(`from ${nx}, its own device now`),
      600,
    ),
    JSON.stringify(await notesOn(y)),
  );
  record(
    `${nx}: holds what ${ny} wrote after`,
    await until(
      async () =>
        (await notesOn(x)).includes(`from ${ny}, after ${nx} changed`),
      600,
    ),
    JSON.stringify(await notesOn(x)),
  );
  // Its own signature may have been held by no other peer: it is carried as
  // a checked copy when it was signed on v1.5 (VAULT_TEST_HOLD_V16 makes the
  // instances sign there, as every Vault before 1.8.0 did). One signed on
  // v1.6 itself under the shared key cannot be a copy (board V11).
  record(
    `${nx}: still lists both signatures`,
    await until(async () => {
      const l = await signaturesOn(x);
      return l.includes(signA1.hash) && l.includes(signB.hash);
    }, 420),
    JSON.stringify(await signaturesOn(x)),
  );
  // The other install: left on the identity's key it keeps what two chains
  // under one key left in its conductor (publish fails after each restart;
  // a peer may hold a warrant against the key). The first leaves it word in
  // a private record, and it is asked to take a key of its own too.
  const t3 = Date.now();
  record(
    `${ny}: is told by ${nx} and asks for the same step`,
    await until(
      async () => {
        const st = (await sameKey(y)).status;
        return st?.elsewhere === true && st?.told_by_other === true;
      },
      900,
      10_000,
    ),
    `${Math.round((Date.now() - t3) / 1000)} s; ${JSON.stringify((await sameKey(y)).status)}`,
  );
  // The other way round: this one moves to v1.7 while it still runs as the
  // identity's key, and takes a key of its own after.
  if (V17) {
    const tv = Date.now();
    record(
      `${ny}: moves to signing v1.7 first, still as the identity's key`,
      await until(
        async () => (await op(y, { op: "v17-release" })).switched === true,
        1200,
        10_000,
      ),
      `${Math.round((Date.now() - tv) / 1000)} s ${JSON.stringify(await signingLines(y))}`,
    );
    record(
      `${ny}: lists both signatures after its move`,
      await until(async () => {
        const l = await signaturesOn(y);
        return l.includes(signA1.hash) && l.includes(signB.hash);
      }, 600),
      JSON.stringify(await signaturesOn(y)),
    );
  }
  const t4 = Date.now();
  const ownY = await askOwnKey(y);
  record(
    `${ny}: is given a key of its own`,
    typeof ownY.carried === "number" && ownY.carried > 0,
    `${JSON.stringify(ownY).slice(0, 240)} in ${Math.round((Date.now() - t4) / 1000)} s`,
  );
  if (typeof ownY.carried !== "number") return;
  record(
    `${ny}: conductor and cells ready under the new key`,
    (await waitConductorReady(y, 300)) && (await waitCellsReady(y, 300)) >= 0,
  );
  const [endX, endY] = [
    await op(x, { op: "status" }),
    await op(y, { op: "status" }),
  ];
  record(
    "nothing runs as the identity's key any more: each has a key of its own, one identity",
    endX.own_conductor_key === true &&
      endY.own_conductor_key === true &&
      endX.agent_pub_key === stA.agent_pub_key &&
      endY.agent_pub_key === stA.agent_pub_key,
    JSON.stringify({ x: endX.own_conductor_key, y: endY.own_conductor_key }),
  );
  await op(y, { op: "v16-release" });
  const everything = [
    ...mine,
    ...theirs,
    `from ${nx}, its own device now`,
    `from ${ny}, after ${nx} changed`,
  ];
  const t5 = Date.now();
  record(
    `${ny}: holds every private record again (its own carried, the rest from ${nx})`,
    await until(async () => {
      const n = await notesOn(y);
      return everything.every((t) => n.includes(t));
    }, 900),
    `${Math.round((Date.now() - t5) / 1000)} s; ${JSON.stringify(await notesOn(y))}`,
  );
  record(
    `${ny}: nothing is left to carry`,
    await until(async () => (await sameKey(y)).status?.carrying === false, 900),
    JSON.stringify((await sameKey(y)).status),
  );
  const lateY = await op(y, {
    op: "write",
    text: `from ${ny}, its own device too`,
  });
  const lateX = await op(x, {
    op: "write",
    text: `from ${nx}, with both changed`,
  });
  record(
    "both write a private record with both changed",
    !!lateY.action_hash && !!lateX.action_hash,
    JSON.stringify({ y: lateY, x: lateX }).slice(0, 240),
  );
  const t6 = Date.now();
  record(
    `${nx}: holds what ${ny} wrote`,
    await until(
      async () => (await notesOn(x)).includes(`from ${ny}, its own device too`),
      900,
    ),
    `${Math.round((Date.now() - t6) / 1000)} s`,
  );
  record(
    `${ny}: holds what ${nx} wrote`,
    await until(
      async () => (await notesOn(y)).includes(`from ${nx}, with both changed`),
      900,
    ),
    `${Math.round((Date.now() - t6) / 1000)} s`,
  );
  record(
    `${ny}: lists both signatures`,
    await until(async () => {
      const l = await signaturesOn(y);
      return l.includes(signA1.hash) && l.includes(signB.hash);
    }, 600),
    JSON.stringify(await signaturesOn(y)),
  );
  record(
    `${nx}: still lists both signatures with both changed`,
    await until(async () => {
      const l = await signaturesOn(x);
      return l.includes(signA1.hash) && l.includes(signB.hash);
    }, 600),
    JSON.stringify(await signaturesOn(x)),
  );
  record(
    "neither asks for anything more",
    (await sameKey(x)).status?.elsewhere === false &&
      (await sameKey(y)).status?.elsewhere === false,
    JSON.stringify({
      x: (await sameKey(x)).status,
      y: (await sameKey(y)).status,
    }),
  );
  record(
    `${nx}: no longer says another install runs as its key`,
    (await sameKey(x)).status?.elsewhere === false,
    JSON.stringify(await sameKey(x)),
  );
  if (V17) {
    // Whichever order each took, every signature is one row on each.
    const rowsOf = async (port) => {
      const l = await signaturesOn(port);
      return [signA1.hash, signB.hash].map(
        (h) => l.filter((x) => x === h).length,
      );
    };
    record(
      "both write on signing v1.7",
      (await signingLines(x)).writes_on === "1.7" &&
        (await signingLines(y)).writes_on === "1.7",
      JSON.stringify({ x: await signingLines(x), y: await signingLines(y) }),
    );
    record(
      "each lists each signature exactly once",
      await until(
        async () =>
          [...(await rowsOf(x)), ...(await rowsOf(y))].every((n) => n === 1),
        600,
        15_000,
      ),
      JSON.stringify({ x: await rowsOf(x), y: await rowsOf(y) }),
    );
    await new Promise((r) => setTimeout(r, 180_000));
    record(
      "and still exactly once 3 minutes on",
      [...(await rowsOf(x)), ...(await rowsOf(y))].every((n) => n === 1),
      JSON.stringify({ x: await rowsOf(x), y: await rowsOf(y) }),
    );
  }
  const full = { a: await chains(a), b: await chains(b) };
  if (process.env.VAULT_MATRIX_SAME_KEY_OUT)
    (await import("node:fs")).writeFileSync(
      process.env.VAULT_MATRIX_SAME_KEY_OUT,
      JSON.stringify(full, null, 1),
    );
}

/** Web-era signatures on a 0.7-only session: a migrated identity (its phrase
 *  in VAULT_MATRIX_WEBERA_PHRASE_FILE, default ~/.config/flowsta/staging-webera-phrase)
 *  restored on a FRESH instance; the Overview's counts must come from the
 *  0.7 read alone. VAULT_MATRIX_WEBERA_EXPECT="current,amendments" pins the counts. */
async function webEraLeg() {
  console.log(
    "\n── Web-era leg (migrated identity restored on 1.7.0, counts from the 0.7 read)",
  );
  const port = Number(process.env.VAULT_MATRIX_PORT || 0);
  if (!port) {
    record(
      "web-era leg skipped - set VAULT_MATRIX_PORT to a FRESH test instance",
      true,
    );
    return;
  }
  const fs = await import("node:fs");
  const file =
    process.env.VAULT_MATRIX_WEBERA_PHRASE_FILE ||
    `${process.env.HOME}/.config/flowsta/staging-webera-phrase`;
  let phrase = "";
  try {
    phrase = fs.readFileSync(file, "utf8").trim();
  } catch {
    /* none */
  }
  if (phrase.split(/\s+/).length !== 24) {
    record("web-era leg skipped - no 24-word phrase in " + file, true);
    return;
  }
  const fresh = await vaultFetch(port, "/status");
  if (fresh.data?.initialized !== false) {
    record("web-era leg skipped - instance already holds an identity", true);
    return;
  }
  const password = `Matrix-webera-${randomHash().slice(0, 12)}!`;
  const t0 = Date.now();
  // Two doors. `restore` (default): the phrase of an identity that already
  // lives in a Vault - the wizard's offline restore, which gives this
  // instance a key of its own. `migrate`: the phrase of a WEB account that
  // was never in a Vault - the phrase-first upgrade (a legacy-shaped vault
  // from the phrase, then /dev/run-upgrade), which brings the account over
  // with its web key and owes the web-era carry. `migrate` is asked for by
  // name and only with a phrase never used before: the legacy-shaped vault
  // runs as the phrase's own key, and every run on a FRESH instance starts
  // another chain under that key on the network (until 2026-11-13 this leg
  // did so to the fixture identity on every run).
  const mode = process.env.VAULT_MATRIX_WEBERA_MODE || "restore";
  if (mode === "migrate") {
    const legacy = await vaultFetch(port, "/dev/setup-legacy-vault", {
      method: "POST",
      body: { phrase, password },
    });
    record(
      "web account: a legacy-shaped vault from the phrase",
      legacy.status === 200,
      `${legacy.status} ${legacy.data?.error || ""} ${legacy.data?.description || ""}`,
    );
    if (legacy.status !== 200) return;
    record(
      "conductor ready on the legacy vault",
      await waitConductorReady(port, 180),
    );
    const t1 = Date.now();
    const up = await vaultFetch(port, "/dev/run-upgrade", {
      method: "POST",
      body: { phrase },
    });
    if (
      up.status !== 200 &&
      /already upgraded|device_hosted/i.test(up.data?.description || "")
    ) {
      // The account was brought over on an earlier run: it lives in a Vault
      // now, so this is the restore of a moved web-era identity instead.
      record(
        "web account already brought over on an earlier run - restoring it instead",
        true,
        (up.data?.description || "").slice(0, 120),
      );
      await vaultFetch(port, "/dev/reset", { method: "POST" });
      const restored = await vaultFetch(port, "/dev/setup-identity", {
        method: "POST",
        body: { api_url: API, password, phrase, restore: true },
      });
      record(
        "restore from the phrase on a fresh instance",
        restored.status === 200 && restored.data?.restored === true,
        `${restored.status} ${restored.data?.error || ""}`,
      );
      if (restored.status !== 200) return;
    } else {
      record(
        "web account: the phrase-first upgrade brings it over",
        up.status === 200 && !!up.data?.agent_pub_key,
        `${up.status} ${up.data?.error || ""} ${(up.data?.description || "").slice(0, 160)} in ${Date.now() - t1} ms; records_migrated=${up.data?.records_migrated}`,
      );
      if (up.status !== 200) return;
    }
  } else {
    const restored = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: { api_url: API, password, phrase, restore: true },
    });
    record(
      "restore from the phrase on a fresh instance",
      restored.status === 200 && restored.data?.restored === true,
      `${restored.status} ${restored.data?.error || ""} in ${Date.now() - t0} ms`,
    );
    if (restored.status !== 200) return;
  }
  record("conductor ready", await waitConductorReady(port, 240));
  const cellSecs = await waitCellsReady(port, 240);
  record("cells ready", cellSecs >= 0, `${cellSecs} s`);
  const dev0 = await devOf(port);
  record(
    "move marker present (0.7 is the line)",
    dev0.move?.moved === true && dev0.move?.line === "V07",
    JSON.stringify(dev0.move?.marker || null),
  );
  // A migrated web account owes the web-era carry: the 0.6 line runs until
  // its signatures are on 0.7 (the first network reads of a cold conductor
  // land minutes in; one try per devices round).
  const carried = await (async () => {
    const deadline = Date.now() + 720_000;
    while (Date.now() < deadline) {
      const d = await devOf(port);
      if (d.move?.marker?.web_era_carried === true) return true;
      await new Promise((r) => setTimeout(r, 10_000));
    }
    return false;
  })();
  const dev = await devOf(port);
  record(
    "web-era carry complete (marker: web_era_carried)",
    carried,
    JSON.stringify({
      web_era_carried: dev.move?.marker?.web_era_carried,
      web_era_signatures: dev.move?.marker?.web_era_signatures,
      last_pass: dev.move?.last_pass && {
        web_era_06: dev.move.last_pass.web_era_06,
        web_era_carried: dev.move.last_pass.web_era_carried,
        error: dev.move.last_pass.error,
      },
    }),
  );
  const lines = await linesOf(port);
  record(
    "lines: 0.7 serving",
    lines["holochain-0.7"] === "serving",
    JSON.stringify(lines),
  );
  // The first network reads of a cold conductor land minutes in: wait for a
  // non-empty list that holds still for 30 s.
  let sigs = [];
  let stableSince = 0;
  const deadline = Date.now() + 480_000;
  while (Date.now() < deadline) {
    const now = (await vaultFetch(port, "/signatures")).data?.signatures || [];
    if (now.length && now.length === sigs.length) {
      if (!stableSince) stableSince = Date.now();
      else if (Date.now() - stableSince > 30_000) {
        sigs = now;
        break;
      }
    } else {
      stableSince = 0;
    }
    sigs = now;
    await new Promise((r) => setTimeout(r, 5000));
  }
  const counts = foldCounts(sigs);
  // The carry pass says how many web-era records the 0.6 line held; the 0.7
  // read must list that many (an account with none reads none).
  const pass = (await devOf(port)).move?.last_pass || {};
  record(
    "the web-era carry pass ran and the 0.7 read lists what it carried",
    typeof pass.web_era_06 === "number" &&
      pass.web_era_complete === true &&
      sigs.length === pass.web_era_06 &&
      sigs.every((x) => /0\.7/.test(x.signing_app_id || "")),
    `${sigs.length} rows on 0.7; pass web_era_06=${pass.web_era_06} carried=${pass.web_era_carried} complete=${pass.web_era_complete}`,
  );
  record(
    "every amendment folds onto a listed original (no supersedes names a hash that is not in the list)",
    counts.dangling.length === 0,
    JSON.stringify(counts),
  );
  const expect = (process.env.VAULT_MATRIX_WEBERA_EXPECT || "")
    .split(",")
    .map((n) => Number(n));
  if (
    expect.length === 2 &&
    expect.every((n) => Number.isFinite(n) && n >= 0) &&
    process.env.VAULT_MATRIX_WEBERA_EXPECT
  ) {
    record(
      `Overview counts: ${expect[0]} signatures, ${expect[1]} amendments`,
      counts.current === expect[0] && counts.amendments === expect[1],
      JSON.stringify(counts),
    );
  } else {
    record(
      `Overview counts noted (set VAULT_MATRIX_WEBERA_EXPECT="${counts.current},${counts.amendments}" to pin them)`,
      true,
      JSON.stringify(counts),
    );
  }
  // The listen window (matrix-webera.sh gives the app a short one): restored,
  // the only device, nobody heard - once the window closes and a pass has
  // carried everything, the devices round stops the 0.6 line.
  if (process.env.VAULT_TEST_ALONE_WINDOW) {
    const t1 = Date.now();
    let linesNow = await linesOf(port);
    while (Date.now() - t1 < 420_000 && linesNow["holochain-0.6"] !== "off") {
      await new Promise((r) => setTimeout(r, 5000));
      linesNow = await linesOf(port);
    }
    record(
      `alone window (${process.env.VAULT_TEST_ALONE_WINDOW} s,rounds): the 0.6 line stops in-session once it closes (nobody heard)`,
      linesNow["holochain-0.6"] === "off" &&
        linesNow["holochain-0.7"] === "serving",
      `${Math.round((Date.now() - t1) / 1000)} s; ${JSON.stringify(linesNow)}`,
    );
    // The line reads off as its stop begins; the marker records the
    // retirement once the stop is done (up to its 5 s grace, gate 11-03).
    let m = {};
    const t2 = Date.now();
    while (Date.now() - t2 < 30_000) {
      m = (await devOf(port)).move?.marker || {};
      if (m.line_06_needed === false) break;
      await new Promise((r) => setTimeout(r, 1000));
    }
    record(
      "alone window: the marker says restored, no 0.6 line needed",
      m.restored === true && m.line_06_needed === false,
      JSON.stringify(m),
    );
  }
}

/** The move, through the app: `move-before` runs on a 1.6.1 (0.6-only) instance -
 *  create, sign, amend - and writes VAULT_MATRIX_MOVE_STATE; `move-after` runs on
 *  the SAME data folder opened by 1.7.0 - unlock, both lines, the move, the
 *  carried records and the fold; `move-retired` on the next launch - 0.6 gone,
 *  the list unchanged; `move-update` with the marker put back in 1.7.0's shape
 *  - the 0.6 line starts once and stops in-session after a complete pass (the
 *  session's primary is 0.7; the move's own session keeps 0.6 as its primary).
 *  scripts/matrix-move.sh drives the four launches. */
async function moveLeg(stage) {
  console.log(`\n── Move leg (${stage})`);
  const port = Number(process.env.VAULT_MATRIX_PORT || 0);
  if (!port) {
    record("move leg skipped - set VAULT_MATRIX_PORT", true);
    return;
  }
  const fs = await import("node:fs");
  const stateFile =
    process.env.VAULT_MATRIX_MOVE_STATE || "/tmp/vault-matrix-move-state.json";
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const sigsOn = async () =>
    (await vaultFetch(port, "/signatures")).data?.signatures || [];
  const signOn = async (body) => {
    const sub = await vaultFetch(port, "/sign-document", {
      method: "POST",
      body: { ...body, job: true },
    });
    if (sub.status !== 200 || !sub.data?.job_id)
      return {
        stage: "failed",
        error: `${sub.status} ${JSON.stringify(sub.data)}`,
      };
    let last = {};
    const deadline = Date.now() + 300_000;
    while (Date.now() < deadline) {
      last =
        (await vaultFetch(port, `/op-status/${sub.data.job_id}`)).data || {};
      if (last.stage === "done" || last.stage === "failed") break;
      await sleep(1000);
    }
    return last;
  };
  if (stage === "move-before") {
    const fresh = await vaultFetch(port, "/status");
    if (fresh.data?.initialized !== false) {
      record("move-before skipped - instance already holds an identity", true);
      return;
    }
    const password = `Matrix-move-${randomHash().slice(0, 12)}!`;
    const created = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password,
        email: `matrix-move-${Date.now()}@example.com`,
        display_name: "Matrix Move",
      },
    });
    record(
      "1.6.1: identity created",
      created.status === 200 && !!created.data?.agent_pub_key,
      `${created.status} ${created.data?.error || ""}`,
    );
    if (created.status !== 200) return;
    record("1.6.1: conductor ready", await waitConductorReady(port, 180));
    record("1.6.1: cells ready", (await waitCellsReady(port, 180)) >= 0);
    const d = await devOf(port);
    record(
      "1.6.1: no move marker, no lines field (a 1.6.1 build)",
      d.move === undefined && d.holochain_lines === undefined,
      JSON.stringify({ move: d.move, lines: d.holochain_lines }),
    );
    const hashA = randomHash();
    const sign = await signOn(signBody(hashA));
    record(
      "1.6.1: sign publishes on 0.6",
      sign.stage === "done" && !!sign.result?.action_hash,
      JSON.stringify(sign).slice(0, 160),
    );
    const aHash = sign.result?.action_hash;
    const amend = await signOn(
      signBody(hashA, {
        supersedes: aHash,
        thumbnail: TINY_PNG_2,
        comment: "amended before the move",
      }),
    );
    record(
      "1.6.1: amend publishes on 0.6",
      amend.stage === "done" && !!amend.result?.action_hash,
      JSON.stringify(amend).slice(0, 160),
    );
    const bHash = amend.result?.action_hash;
    let sigs = [];
    for (let i = 0; i < 20 && sigs.length < 2; i++) {
      sigs = await sigsOn();
      if (sigs.length < 2) await sleep(3000);
    }
    const counts = foldCounts(sigs);
    record(
      "1.6.1: the list reads 1 signature + 1 amendment",
      counts.total === 2 && counts.current === 1 && counts.amendments === 1,
      JSON.stringify(counts),
    );
    fs.writeFileSync(
      stateFile,
      JSON.stringify(
        {
          password,
          agent: created.data.agent_pub_key,
          did: created.data.did,
          hashA,
          aHash,
          bHash,
        },
        null,
        2,
      ),
    );
    record(`state written to ${stateFile}`, true);
    return;
  }
  const saved = JSON.parse(fs.readFileSync(stateFile, "utf8"));
  const st0 = await vaultFetch(port, "/status");
  record(
    `${stage}: the identity is there and locked`,
    st0.data?.initialized === true && st0.data?.unlocked === false,
    JSON.stringify({
      initialized: st0.data?.initialized,
      unlocked: st0.data?.unlocked,
    }),
  );
  const un = await vaultFetch(port, "/dev/unlock-with-password", {
    method: "POST",
    body: { password: saved.password },
  });
  record(
    `${stage}: unlocks with the 1.6.1 password`,
    un.status === 200 && un.data?.success === true,
    `${un.status} ${un.data?.error || ""}`,
  );
  record(`${stage}: conductor ready`, await waitConductorReady(port, 240));
  if (stage === "move-after") {
    const lines0 = await linesOf(port);
    record(
      "move-after: 0.6 is the line at first (serving), 0.7 coming up",
      lines0["holochain-0.6"] === "serving" &&
        ["starting", "serving"].includes(lines0["holochain-0.7"]),
      JSON.stringify(lines0),
    );
    // The move needs the 0.7 cells and the first network reads of a cold
    // conductor: minutes. One pass per devices round.
    const t0 = Date.now();
    let dev = {};
    const deadline = Date.now() + 720_000;
    while (Date.now() < deadline) {
      dev = await devOf(port);
      if (dev.move?.moved === true) break;
      await new Promise((r) => setTimeout(r, 5000));
    }
    record(
      "move-after: the identity MOVED to the 0.7 line",
      dev.move?.moved === true,
      `${Math.round((Date.now() - t0) / 1000)} s; last_pass=${JSON.stringify(dev.move?.last_pass || null).slice(0, 200)}`,
    );
    const m = dev.move?.marker || {};
    record(
      "move-after: marker counts the carried records (2 signatures, private records, not born, not restored)",
      m.signatures === 2 &&
        m.private_records >= 1 &&
        m.born === false &&
        m.restored === false,
      JSON.stringify(m),
    );
    record(
      "move-after: 0.7 serving now; 0.6 still attached while the move settles",
      (await linesOf(port))["holochain-0.7"] === "serving",
      JSON.stringify(await linesOf(port)),
    );
    let sigs = [];
    for (let i = 0; i < 40; i++) {
      sigs = await sigsOn();
      if (sigs.length === 2 && sigs.every((x) => x.original_action_hash)) break;
      await sleep(3000);
    }
    const counts = foldCounts(sigs);
    record(
      "move-after: both records are the CARRIED copies (new hashes, each naming its original)",
      sigs.length === 2 &&
        sigs.every(
          (x) =>
            x.original_action_hash && x.action_hash !== x.original_action_hash,
        ),
      JSON.stringify(
        sigs.map((x) => ({
          h: (x.action_hash || "").slice(0, 10),
          orig: (x.original_action_hash || "").slice(0, 10),
          app: x.signing_app_id,
        })),
      ),
    );
    record(
      "move-after: the originals they name are the 0.6 hashes",
      new Set(sigs.map((x) => x.original_action_hash)).size === 2 &&
        sigs.some((x) => x.original_action_hash === saved.aHash) &&
        sigs.some((x) => x.original_action_hash === saved.bHash),
      "",
    );
    record(
      "move-after: the amendment folds onto the carried original (supersedes re-pointed) - 1 signature + 1 amendment",
      counts.current === 1 &&
        counts.amendments === 1 &&
        counts.dangling.length === 0,
      JSON.stringify(counts),
    );
    record(
      "move-after: activity says the Vault synced to the new network",
      (dev.activity || []).includes("records_moved"),
      JSON.stringify(dev.activity || []),
    );
    fs.writeFileSync(
      stateFile,
      JSON.stringify(
        { ...saved, carried: sigs.map((x) => x.action_hash) },
        null,
        2,
      ),
    );
    return;
  }
  // The two records the move carried: each row is that v1.5 copy, or once
  // the device's pass has run (signing_v16) its v1.6 copy, which names the
  // same 0.6 original (the pass rebuilds a carried record's first original).
  const sameTwo = (sigs) =>
    sigs.length === 2 &&
    [saved.aHash, saved.bHash].every((o) =>
      sigs.some((x) => x.original_action_hash === o),
    ) &&
    sigs.every(
      (x) =>
        (saved.carried || []).includes(x.action_hash) ||
        /v1_[67]/.test(x.signing_app_id || ""),
    );
  if (stage === "move-retired") {
    const lines = await linesOf(port);
    const dev = await devOf(port);
    record(
      "move-retired: 0.6 not started (nothing of this identity on it), 0.7 serving",
      lines["holochain-0.6"] === "off" && lines["holochain-0.7"] === "serving",
      JSON.stringify(lines),
    );
    record(
      "move-retired: marker says no 0.6 line needed",
      dev.move?.moved === true && dev.move?.marker?.line_06_needed === false,
      JSON.stringify(dev.move?.marker || null),
    );
    record(
      "move-retired: cells ready on 0.7 alone",
      (await waitCellsReady(port, 180)) >= 0,
    );
    let sigs = [];
    for (let i = 0; i < 40; i++) {
      sigs = await sigsOn();
      if (sigs.length === 2) break;
      await sleep(3000);
    }
    const counts = foldCounts(sigs);
    record(
      "move-retired: the same two carried records (or their copies on a later signing DNA), 1 signature + 1 amendment, from the 0.7 read alone",
      sameTwo(sigs) && counts.current === 1 && counts.amendments === 1,
      JSON.stringify({
        ...counts,
        rows: sigs.map((x) => ({
          h: (x.action_hash || "").slice(0, 10),
          orig: (x.original_action_hash || "").slice(0, 10),
          app: x.signing_app_id,
        })),
      }),
    );
    return;
  }
  if (stage === "move-update") {
    // A marker in 1.7.0's shape (matrix-move.sh rewrote it): nothing says a
    // pass carried everything, so the 0.6 line starts once beside the 0.7
    // primary, and the devices round after a complete pass stops it. Its
    // conductor takes ~30 s to start and may serve for only seconds before
    // the check stops it (4 s, 11-06), so a start is any state but off.
    const t1 = Date.now();
    let linesNow = await linesOf(port);
    let sawStarted = (linesNow["holochain-0.6"] || "off") !== "off";
    while (
      Date.now() - t1 < 360_000 &&
      !(sawStarted && linesNow["holochain-0.6"] === "off")
    ) {
      await sleep(2000);
      linesNow = await linesOf(port);
      sawStarted ||= (linesNow["holochain-0.6"] || "off") !== "off";
    }
    record(
      "move-update: the 0.6 line starts once for a 1.7.0 marker (nothing recorded as carried)",
      sawStarted,
      JSON.stringify(linesNow),
    );
    record(
      "move-update: the 0.6 line stops in-session once a pass has carried everything (no device on it)",
      sawStarted &&
        linesNow["holochain-0.6"] === "off" &&
        linesNow["holochain-0.7"] === "serving",
      `${Math.round((Date.now() - t1) / 1000)} s; ${JSON.stringify(linesNow)}`,
    );
    // The marker records the retirement once the stop is done (up to its
    // 5 s grace), after the line already reads off (gate 11-03).
    let dev = {};
    const t2 = Date.now();
    while (Date.now() - t2 < 30_000) {
      dev = await devOf(port);
      if (dev.move?.marker?.line_06_needed === false) break;
      await sleep(1000);
    }
    record(
      "move-update: marker says no 0.6 line needed",
      dev.move?.moved === true && dev.move?.marker?.line_06_needed === false,
      JSON.stringify(dev.move?.marker || null),
    );
    let sigs = [];
    for (let i = 0; i < 40; i++) {
      sigs = await sigsOn();
      if (sigs.length === 2) break;
      await sleep(3000);
    }
    const counts = foldCounts(sigs);
    record(
      "move-update: the same two carried records (or their copies on a later signing DNA), 1 signature + 1 amendment, on 0.7 alone",
      sameTwo(sigs) && counts.current === 1 && counts.amendments === 1,
      JSON.stringify({
        ...counts,
        rows: sigs.map((x) => ({
          h: (x.action_hash || "").slice(0, 10),
          orig: (x.original_action_hash || "").slice(0, 10),
          app: x.signing_app_id,
        })),
      }),
    );
    return;
  }
  record(`unknown move stage ${stage}`, false);
}

async function signingV16Leg(stage) {
  console.log(`\n── Signing v1.6 leg (${stage})`);
  const port = Number(process.env.VAULT_MATRIX_PORT || 0);
  if (!port) {
    record("signing v1.6 leg skipped - set VAULT_MATRIX_PORT", true);
    return;
  }
  const fs = await import("node:fs");
  const stateFile =
    process.env.VAULT_MATRIX_V16_STATE || "/tmp/vault-matrix-v16-state.json";
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const sigsOn = async () =>
    (await vaultFetch(port, "/signatures")).data?.signatures || [];
  const jobOn = async (path, body) => {
    const sub = await vaultFetch(port, path, {
      method: "POST",
      body: { ...body, job: true },
    });
    if (sub.status !== 200 || !sub.data?.job_id)
      return {
        stage: "failed",
        error: `${sub.status} ${JSON.stringify(sub.data)}`,
      };
    let last = {};
    const deadline = Date.now() + 300_000;
    while (Date.now() < deadline) {
      last =
        (await vaultFetch(port, `/op-status/${sub.data.job_id}`)).data || {};
      if (last.stage === "done" || last.stage === "failed") break;
      await sleep(1000);
    }
    return last;
  };
  const isV15 = (x) => /signing_v1_5/.test(x.signing_app_id || "");
  // A device carries what it wrote on v1.5 straight to the newest signing
  // DNA, with no stop at v1.6.
  const isNewest = (x) => /signing_v1_7/.test(x.signing_app_id || "");
  if (stage === "v16-before") {
    const fresh = await vaultFetch(port, "/status");
    if (fresh.data?.initialized !== false) {
      record("v16-before skipped - instance already holds an identity", true);
      return;
    }
    const password = `Matrix-v16-${randomHash().slice(0, 12)}!`;
    const created = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password,
        email: `matrix-v16-${Date.now()}@example.com`,
        display_name: "Matrix V16",
      },
    });
    record(
      "v1.5: identity created",
      created.status === 200 && !!created.data?.agent_pub_key,
      `${created.status} ${created.data?.error || ""}`,
    );
    if (created.status !== 200) return;
    record("v1.5: conductor ready", await waitConductorReady(port, 180));
    record("v1.5: cells ready", (await waitCellsReady(port, 180)) >= 0);
    const d = await devOf(port);
    record(
      "v1.5: the pass is held (signing_v16 false)",
      d.signing_v16 === false,
      JSON.stringify({ signing_v16: d.signing_v16 }),
    );
    const hashA = randomHash();
    const hashB = randomHash();
    const a = await jobOn("/sign-document", signBody(hashA));
    record(
      "v1.5: A signed",
      a.stage === "done" && !!a.result?.action_hash,
      JSON.stringify(a).slice(0, 160),
    );
    const b = await jobOn("/sign-document", signBody(hashB));
    record(
      "v1.5: B signed",
      b.stage === "done" && !!b.result?.action_hash,
      JSON.stringify(b).slice(0, 160),
    );
    const rev = await jobOn("/revoke-signature", {
      action_hash: a.result?.action_hash,
      reason: "matrix: revoked on v1.5",
    });
    record(
      "v1.5: A revoked",
      rev.stage === "done",
      JSON.stringify(rev).slice(0, 160),
    );
    const t1 = await jobOn("/set-thumbnail", {
      action_hash: b.result?.action_hash,
      thumbnail: TINY_PNG,
    });
    const t2 = await jobOn("/set-thumbnail", {
      action_hash: b.result?.action_hash,
      thumbnail: TINY_PNG_2,
    });
    record(
      "v1.5: B thumbnail set, then edited",
      t1.stage === "done" && t2.stage === "done",
      JSON.stringify([t1.stage, t2.stage]),
    );
    let sigs = [];
    for (let i = 0; i < 20; i++) {
      sigs = await sigsOn();
      if (
        sigs.length === 2 &&
        sigs.some((x) => x.revoked) &&
        sigs.some((x) => x.thumbnail === TINY_PNG_2)
      )
        break;
      await sleep(3000);
    }
    record(
      "v1.5: the list reads A revoked, B with the edited thumbnail, both on v1.5",
      sigs.length === 2 &&
        sigs.every(isV15) &&
        sigs.find((x) => x.file_hash === hashA)?.revoked === true &&
        sigs.find((x) => x.file_hash === hashB)?.thumbnail === TINY_PNG_2,
      JSON.stringify(
        sigs.map((x) => ({
          f: (x.file_hash || "").slice(0, 8),
          app: x.signing_app_id,
          revoked: x.revoked,
          thumb: (x.thumbnail || "").slice(-12),
        })),
      ),
    );
    fs.writeFileSync(
      stateFile,
      JSON.stringify(
        {
          password,
          hashA,
          hashB,
          aHash: a.result?.action_hash,
          bHash: b.result?.action_hash,
        },
        null,
        2,
      ),
    );
    record(`state written to ${stateFile}`, true);
    return;
  }
  const saved = JSON.parse(fs.readFileSync(stateFile, "utf8"));
  const un = await vaultFetch(port, "/dev/unlock-with-password", {
    method: "POST",
    body: { password: saved.password },
  });
  record(
    "v1.6: unlocks",
    un.status === 200 && un.data?.success === true,
    `${un.status} ${un.data?.error || ""}`,
  );
  record("v1.6: conductor ready", await waitConductorReady(port, 240));
  const t0 = Date.now();
  let dev = {};
  const deadline = Date.now() + 600_000;
  while (Date.now() < deadline) {
    dev = await devOf(port);
    if (dev.signing_v17 === true) break;
    await sleep(5000);
  }
  record(
    "v1.6: the pass carried everything and switched the writes (straight to v1.7, with no stop at v1.6)",
    dev.signing_v17 === true,
    `${Math.round((Date.now() - t0) / 1000)} s`,
  );
  let sigs = [];
  for (let i = 0; i < 40; i++) {
    sigs = await sigsOn();
    if (sigs.length === 2 && sigs.every(isNewest)) break;
    await sleep(3000);
  }
  const show = JSON.stringify(
    sigs.map((x) => ({
      f: (x.file_hash || "").slice(0, 8),
      app: x.signing_app_id,
      orig: (x.original_action_hash || "").slice(0, 10),
      revoked: x.revoked,
      thumb: (x.thumbnail || "").slice(-12),
    })),
  );
  record(
    "v1.6: still two rows, both the carried copies",
    sigs.length === 2 && sigs.every(isNewest),
    show,
  );
  record(
    "v1.6: each copy names its v1.5 original",
    sigs.some((x) => x.original_action_hash === saved.aHash) &&
      sigs.some((x) => x.original_action_hash === saved.bHash),
    show,
  );
  record(
    "v1.6: A is still revoked, B keeps the edited thumbnail",
    sigs.find((x) => x.file_hash === saved.hashA)?.revoked === true &&
      sigs.find((x) => x.file_hash === saved.hashB)?.thumbnail === TINY_PNG_2,
    show,
  );
  // Writes now go to the newest signing DNA (a fresh identity has used its two free
  // signatures, so a revocation and a thumbnail, which use none).
  const bRow = sigs.find((x) => x.file_hash === saved.hashB);
  const aRow = sigs.find((x) => x.file_hash === saved.hashA);
  const revB = await jobOn("/revoke-signature", {
    action_hash: bRow?.action_hash,
    reason: "matrix: revoked on v1.6",
  });
  record(
    "v1.6: B revoked on its carried copy",
    revB.stage === "done",
    JSON.stringify(revB).slice(0, 160),
  );
  const thA = await jobOn("/set-thumbnail", {
    action_hash: aRow?.action_hash,
    thumbnail: TINY_PNG_2,
  });
  record(
    "v1.6: A given a thumbnail on its carried copy",
    thA.stage === "done",
    JSON.stringify(thA).slice(0, 160),
  );
  let after = [];
  for (let i = 0; i < 20; i++) {
    after = await sigsOn();
    if (
      after.find((x) => x.file_hash === saved.hashB)?.revoked &&
      after.find((x) => x.file_hash === saved.hashA)?.thumbnail === TINY_PNG_2
    )
      break;
    await sleep(3000);
  }
  record(
    "v1.6: the list reads both writes, still two rows on the DNA written on now",
    after.length === 2 &&
      after.every(isNewest) &&
      after.find((x) => x.file_hash === saved.hashB)?.revoked === true &&
      after.find((x) => x.file_hash === saved.hashA)?.thumbnail === TINY_PNG_2,
    JSON.stringify(
      after.map((x) => ({
        f: (x.file_hash || "").slice(0, 8),
        app: x.signing_app_id,
        revoked: x.revoked,
        thumb: (x.thumbnail || "").slice(-20),
      })),
    ),
  );
}

// ── The list of nodes, from the nodes (--phase=nodelist) ─────────────────
// One FRESH instance on staging with a throwaway identity. Its first
// device has a key of its own from the start, holds a certificate before
// Flowsta's service has answered anything, and takes the list of nodes
// from the nodes: with Flowsta's service left out, and again on the grant
// it kept. Started with VAULT_TEST_FIRST_AS_IDENTITY_KEY=1 the install is
// made as installs were before: it asks no node until it is given a key
// of its own, and then does.
async function runNodeListLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  if (!a)
    throw new Error(
      "--phase=nodelist needs VAULT_MATRIX_PORT (a FRESH instance)",
    );
  const old = !!process.env.VAULT_TEST_FIRST_AS_IDENTITY_KEY;
  const op = async (body) =>
    (await vaultFetch(a, "/dev/devices", { method: "POST", body })).data || {};
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const made = await vaultFetch(a, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: `Matrix-nodes-${randomHash().slice(0, 12)}!`,
      email: `matrix-nodes-${Date.now()}@example.com`,
      display_name: "Matrix Nodes",
    },
  });
  record(
    "A created on staging",
    made.status === 200 && !!made.data?.agent_pub_key,
    `${made.status} ${made.data?.error || ""}`,
  );
  if (made.status !== 200) return;
  record("conductor ready", await waitConductorReady(a, 180));
  record("cells ready", (await waitCellsReady(a, 300)) >= 0);
  const st = await op({ op: "status" });
  if (old) {
    record(
      "made as before: the first device runs as its identity's key",
      st.own_conductor_key === false,
      JSON.stringify(st).slice(0, 200),
    );
    const before = await op({ op: "node-list" });
    record(
      "as its identity's key the device asks no node, and has the list from Flowsta",
      before.sequence >= 32 &&
        before.nodes_agree === 0 &&
        before.api_asked === true,
      JSON.stringify(before).slice(0, 200),
    );
    let own;
    for (let i = 0; ; i++) {
      own = await op({ op: "own-key" });
      if (
        i >= 15 ||
        !/not_ready|already_running/.test(String(own.failed ?? ""))
      )
        break;
      await sleep(20_000);
    }
    record(
      "A is given a key of its own",
      typeof own.carried === "number",
      JSON.stringify(own).slice(0, 240),
    );
    if (typeof own.carried !== "number") return;
    record(
      "conductor and cells ready under the new key",
      (await waitConductorReady(a, 300)) && (await waitCellsReady(a, 300)) >= 0,
    );
  } else {
    record(
      "a new identity's first device has a key of its own, and is not a device added to another",
      st.own_conductor_key === true && st.joined_existing === false,
      JSON.stringify(st).slice(0, 200),
    );
  }
  // A conductor that has just started finds the nodes within a few minutes.
  let alone = {};
  const t0 = Date.now();
  while (Date.now() - t0 < 12 * 60_000) {
    alone = await op({ op: "node-list", api: false });
    if (alone.nodes_agree >= 2) break;
    // A node answers one asker once a minute at most.
    await sleep(65_000);
  }
  record(
    "with Flowsta's service left out, both staging nodes hand over the list",
    alone.sequence >= 32 && alone.nodes_agree >= 2 && alone.api_asked === false,
    `${Math.round((Date.now() - t0) / 1000)} s ${JSON.stringify(alone).slice(0, 200)}`,
  );
  await sleep(65_000);
  const again = await op({ op: "node-list" });
  record(
    "asked again, the nodes answer again (the grant is kept, not made anew)",
    again.sequence === alone.sequence && again.nodes_agree >= 2,
    JSON.stringify(again).slice(0, 200),
  );
}

// ── Lost-device leg (--phase=lost) ───────────────────────────────────────
// Two FRESH instances on staging. A makes a throwaway identity (its first
// device has a key of its own) and signs a file. Then A is gone for good:
// locked, its conductors off, never back in this run. B is set up from the
// recovery phrase alone. What a person who lost their only device needs:
// the same identity, nothing asked beyond the phrase, what they signed
// listed again, and a new signature made here listed beside it.
async function runLostLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=lost needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const op = async (port, body) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body })).data ||
    {};
  const PNG =
    "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
  const sign = async (port, label) => {
    const hash = randomHash();
    const sub = await vaultFetch(port, "/sign-document", {
      method: "POST",
      body: {
        file_hash: hash,
        label,
        app_name: "Lost leg",
        comment: "automated run",
        thumbnail: PNG,
        commit: true,
      },
    });
    if (sub.status === 200 && sub.data?.success === true && !sub.data?.job_id)
      return { hash, stage: "done" };
    if (sub.status !== 200 || !sub.data?.job_id)
      return {
        hash,
        stage: "failed",
        error: `${sub.status} ${JSON.stringify(sub.data).slice(0, 200)}`,
      };
    const until = Date.now() + 300_000;
    let last = {};
    while (Date.now() < until) {
      last =
        (await vaultFetch(port, `/op-status/${sub.data.job_id}`)).data || {};
      if (last.stage === "done" || last.stage === "failed") break;
      await sleep(1000);
    }
    return { hash, ...last };
  };
  // The hashes listed on a device, asked until `want` are all there.
  const listed = async (port, want, secs) => {
    const until = Date.now() + secs * 1000;
    let have = [];
    for (;;) {
      const r = await vaultFetch(port, "/signatures").catch(() => null);
      if (r?.status === 200)
        have = (r.data?.signatures || []).map((x) => x.file_hash);
      if (want.every((h) => have.includes(h)) || Date.now() > until)
        return have;
      await sleep(10_000);
    }
  };

  const password = `Matrix-lost-${randomHash().slice(0, 12)}!`;
  const made = await vaultFetch(a, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password,
      email: `matrix-lost-${Date.now()}@example.com`,
      display_name: "Matrix Lost",
    },
  });
  record(
    "A created on staging, with its recovery phrase",
    made.status === 200 && !!made.data?.agent_pub_key && !!made.data?.phrase,
    `${made.status} ${made.data?.error || ""}`,
  );
  if (made.status !== 200 || !made.data?.phrase) return;
  const { agent_pub_key: agent, did, phrase } = made.data;
  record("A: conductor ready", await waitConductorReady(a, 180));
  record("A: cells ready", (await waitCellsReady(a, 300)) >= 0);
  const stA = await op(a, { op: "status" });
  record(
    "A, the identity's first device, has a key of its own",
    stA.own_conductor_key === true,
    JSON.stringify(stA).slice(0, 200),
  );
  const first = await sign(a, "lost-leg-first.txt");
  record(
    "A signs a file",
    first.stage === "done",
    `${first.stage} ${first.error || ""}`,
  );
  if (first.stage !== "done") return;
  const onA = await listed(a, [first.hash], 300);
  record("A lists it", onA.includes(first.hash), `${onA.length} listed`);
  // What A published needs to be held by others before A goes: the nodes
  // take a new record within a few minutes.
  await sleep(5 * 60_000);

  const locked = await vaultFetch(a, "/dev/lock", { method: "POST", body: {} });
  let linesA = {};
  for (let i = 0; i < 30; i++) {
    linesA = await linesOf(a);
    if (Object.values(linesA).every((state) => state === "off")) break;
    await sleep(2000);
  }
  record(
    "A is gone: locked, with no conductor running",
    locked.status === 200 &&
      Object.values(linesA).every((state) => state === "off"),
    JSON.stringify(linesA),
  );

  // Asked of Flowsta's public record, which reads the signing network
  // through its own conductor: does the network hold it with A gone?
  const publicly = async (hash) => {
    const r = await fetch(`${API}/api/v1/sign-it/verify?hash=${hash}`)
      .then(async (x) => ({ status: x.status, data: await x.json() }))
      .catch((e) => ({ status: 0, data: { error: String(e) } }));
    return `${r.status} count=${r.data?.count ?? "?"}`;
  };
  console.log(
    `  the first file ${first.hash}; the public record with A gone: ${await publicly(first.hash)}`,
  );
  const t0 = Date.now();
  const restored = await vaultFetch(b, "/dev/setup-identity", {
    method: "POST",
    body: { api_url: API, password, phrase, restore: true },
  });
  record(
    "B is set up from the recovery phrase alone",
    restored.status === 200 && restored.data?.restored === true,
    `${restored.status} ${restored.data?.error || ""} in ${Date.now() - t0} ms`,
  );
  if (restored.status !== 200) return;
  record(
    "B is the same identity (agent key and DID)",
    restored.data?.agent_pub_key === agent && restored.data?.did === did,
    `${String(restored.data?.agent_pub_key).slice(0, 16)} vs ${agent.slice(0, 16)}`,
  );
  record("B: conductor ready", await waitConductorReady(b, 300));
  record("B: cells ready", (await waitCellsReady(b, 420)) >= 0);
  const stB = await op(b, { op: "status" });
  record(
    "B has a key of its own too, and nothing waits on the person",
    stB.own_conductor_key === true,
    JSON.stringify(stB).slice(0, 300),
  );
  const t1 = Date.now();
  const onB = await listed(b, [first.hash], 25 * 60);
  record(
    "B lists what was signed on the lost device",
    onB.includes(first.hash),
    `${onB.length} listed after ${Math.round((Date.now() - t1) / 1000)} s`,
  );
  console.log(
    `  the public record after B's wait: ${await publicly(first.hash)}; B knows of: ${JSON.stringify(await op(b, { op: "status" })).slice(0, 600)}`,
  );
  const second = await sign(b, "lost-leg-second.txt");
  record(
    "B signs a new file as the same identity",
    second.stage === "done",
    `${second.stage} ${second.error || ""}`,
  );
  const both = await listed(b, [first.hash, second.hash], 300);
  record(
    "B lists both",
    both.includes(first.hash) && both.includes(second.hash),
    `${both.length} listed`,
  );
  const linesEnd = await linesOf(a);
  record(
    "A stayed gone through it all",
    Object.values(linesEnd).every((state) => state === "off"),
    JSON.stringify(linesEnd),
  );
}

// ── Username leg (--phase=username) ──────────────────────────────────────
// Two FRESH instances on staging, each a throwaway identity. A's email is
// marked verified through the staging test door (no real address), A takes
// a username, and B finds A by it: from Flowsta at once, and from the
// identity network alone once A's signed statement is there. Then A turns
// "people can find me by my username" off and the network stops answering.
// Mail handed from one Vault straight to another. Two people, each on a
// first device with a key of its own. They meet through Flowsta's mailbox
// (there is no other way to a person's device the first time); from then
// on each knows where the other's device is reached. The mailbox is then
// taken away from both, and an agreement still goes across and comes back
// signed.
async function runMailboxLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  const offFile = process.env.VAULT_TEST_MAILBOX_OFF_FILE || "";
  if (!a || !b || !offFile)
    throw new Error(
      "--phase=mailbox needs VAULT_MATRIX_PORT, VAULT_MATRIX_RESTORE_PORT (two FRESH instances) and VAULT_TEST_MAILBOX_OFF_FILE, set for the instances too",
    );
  const fs = await import("node:fs");
  fs.rmSync(offFile, { force: true });
  const stamp = Date.now();
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-mail-${randomHash().slice(0, 12)}!`,
        email: `matrix-mail-${tag}-${stamp}@example.com`,
        display_name: `Matrix Mail ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `${tag.toUpperCase()}: conductor ready`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const short = (v) => JSON.stringify(v ?? null).slice(0, 220);
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", { method: "POST", body });
    return { ok: r.status === 200, data: r.data?.data, why: r.data?.description || "" };
  };
  const round = (port) => ag(port, { do: "round" });
  const open = async (port, key) => (await ag(port, { do: "open", key })).data;
  const rowOf = async (port, key) =>
    ((await ag(port, { do: "list" })).data || []).find((row) => row.key === key);
  const status = async (port) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body: { op: "status" } })).data || {};
  const counts = async (port) => {
    const s = await status(port);
    return { direct: s.mail_direct, mailbox: s.mail_mailbox, listening: s.mail_listening, inParts: s.mail_in_parts };
  };
  const send = async (port, other, title) => {
    const draft = await ag(port, {
      do: "new",
      template: "blank",
      title,
      other: other.did,
      text: `${title}: the two of us agree to try this out.`,
    });
    const final = await ag(port, { do: "final", key: draft.data?.key, sign: true });
    return { key: final.data?.key, why: draft.why || final.why, problems: final.data?.problems };
  };
  const until = async (test, secs = 120) => {
    const t0 = Date.now();
    for (;;) {
      await round(a);
      await round(b);
      const got = await test();
      if (got) return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, 3000));
    }
  };

  // 1. They meet through the mailbox.
  const first = await send(a, B, "First of two");
  record("A makes an agreement with B, signs it and sends it", !!first.key, short(first));
  if (!first.key) return;
  const arrived = await until(async () => rowOf(b, first.key));
  record("B collects it from the mailbox", arrived.ok, `${arrived.secs} s`);
  const signedB = await ag(b, { do: "act", key: first.key, act: "sign" });
  record("B signs it", signedB.ok, signedB.why);
  const both = await until(async () => {
    const row = await rowOf(a, first.key);
    return row?.state === "in_force" ? row : null;
  });
  record("A has it signed by both, through the mailbox", both.ok, `${both.secs} s ${short(both.got?.state)}`);
  const listening = await until(async () => {
    const [ca, cb] = [await counts(a), await counts(b)];
    return ca.listening && cb.listening ? { a: ca, b: cb } : null;
  }, 180);
  record(
    "both devices take mail directly from the people they deal with",
    listening.ok,
    `${listening.secs} s ${short(listening.got)}`,
  );
  const before = { a: await counts(a), b: await counts(b) };

  // 2. The mailbox is taken away from both.
  fs.writeFileSync(offFile, "off");
  const second = await send(a, B, "Second of two");
  record("with Flowsta's mailbox taken away, A makes a second agreement and sends it", !!second.key, short(second));
  if (!second.key) {
    fs.rmSync(offFile, { force: true });
    return;
  }
  const across = await until(async () => rowOf(b, second.key), 240);
  record(
    "it reaches B all the same, handed over by A's Vault, and is not a request",
    across.ok && across.got?.request === false,
    `${across.secs} s ${short(across.got && { request: across.got.request, state: across.got.state })}`,
  );
  const told = await until(async () => {
    const sent = (await open(a, second.key))?.kept?.sent?.[0];
    return sent?.delivered_at ? sent : null;
  }, 60);
  const afterA = await counts(a);
  record(
    'A reads "Delivered" from B\'s own answer, and counts one mail handed over',
    told.ok && told.got?.receipt == null && afterA.direct > before.a.direct && afterA.mailbox === before.a.mailbox,
    `${told.secs} s ${short(told.got)} ${short({ before: before.a, after: afterA })}`,
  );
  const signedBack = await ag(b, { do: "act", key: second.key, act: "sign" });
  record("B signs the second, the mailbox still away", signedBack.ok, signedBack.why);
  const back = await until(async () => {
    const row = await rowOf(a, second.key);
    return row?.state === "in_force" ? row : null;
  }, 240);
  const afterB = await counts(b);
  record(
    "B's signature comes back to A the same way",
    back.ok && afterB.direct > before.b.direct && afterB.mailbox === before.b.mailbox,
    `${back.secs} s ${short({ before: before.b, after: afterB })}`,
  );

  // A run that sends every mail in parts: both directions went that way.
  if (process.env.VAULT_TEST_MAIL_PARTS)
    record(
      "each mail handed over went in more than one part, and was put together by the other Vault",
      afterA.inParts > 0 && afterB.inParts > 0,
      short({ a: afterA.inParts, b: afterB.inParts }),
    );
  else record("a mail of ordinary size goes in one part", afterA.inParts === 0 && afterB.inParts === 0, short({ a: afterA.inParts, b: afterB.inParts }));

  // 3. The mailbox is back: nothing waits there twice, and nothing was lost.
  fs.rmSync(offFile, { force: true });
  await round(a);
  await round(b);
  const [rowA, rowB] = [await rowOf(a, second.key), await rowOf(b, second.key)];
  record(
    "with the mailbox back, both still hold the second agreement signed by both",
    rowA?.state === "in_force" && rowB?.state === "in_force",
    short({ a: rowA?.state, b: rowB?.state }),
  );
}

async function runUsernameLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=username needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  const { verifyEmail } = await import("./staging-verify-email.mjs");
  let testKey = process.env.VAULT_MATRIX_TEST_KEY || "";
  if (!testKey) {
    try {
      testKey = (await import("node:fs"))
        .readFileSync(
          `${process.env.HOME}/.config/flowsta/staging-test-key`,
          "utf8",
        )
        .trim();
    } catch {
      /* none */
    }
  }
  if (!testKey) {
    record("the staging test key is on this machine", false);
    return;
  }
  const stamp = Date.now();
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-name-${randomHash().slice(0, 12)}!`,
        email: `matrix-name-${tag}-${stamp}@example.com`,
        display_name: `Matrix Name ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `conductor ready after ${tag.toUpperCase()}`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const name = `mx${stamp.toString(36)}`;

  // Without a verified email no username can be taken.
  const early = await vaultFetch(a, "/dev/username", {
    method: "POST",
    body: { api_url: API, username: name },
  });
  record(
    "a username is refused before the email is verified",
    early.status !== 200 &&
      /verify your email/i.test(early.data?.description || ""),
    `${early.status} ${early.data?.description || ""}`,
  );
  const verified = await verifyEmail(A.agent_pub_key, testKey, API);
  record(
    "the staging test door marks A's email verified",
    verified.status === 200,
    `${verified.status} ${JSON.stringify(verified.body)}`,
  );
  const noKey = await verifyEmail(B.agent_pub_key, "x".repeat(40), API);
  record(
    "the door refuses a wrong key",
    noKey.status === 403,
    `${noKey.status}`,
  );
  const claimed = await vaultFetch(a, "/dev/username", {
    method: "POST",
    body: { api_url: API, username: name },
  });
  record(
    `A takes the username ${name}`,
    claimed.status === 200 && claimed.data?.data === name,
    `${claimed.status} ${claimed.data?.description || ""}`,
  );
  if (claimed.status !== 200) return;

  // The Settings card: the name, and on unless the person says otherwise.
  const card = await vaultFetch(a, "/dev/findable");
  record(
    "Settings shows the username, findable by default",
    card.data?.data?.name === name && card.data?.data?.on === true,
    JSON.stringify(card.data?.data),
  );
  const none = await vaultFetch(b, "/dev/findable");
  record(
    "B, with no username, has no card to show",
    none.status === 200 && none.data?.data?.name == null,
    JSON.stringify(none.data?.data),
  );

  // B looks A up as a new agreement would.
  const find = () =>
    vaultFetch(b, "/dev/find-person", { method: "POST", body: { who: name } });
  const first = await find();
  record(
    "B finds A by the username (the card)",
    first.data?.data?.person?.did === A.did &&
      first.data?.data?.person?.username === name,
    `${first.status} ${JSON.stringify(first.data?.data?.person || first.data)}`.slice(
      0,
      200,
    ),
  );
  const waitNetwork = async (want, minutes) => {
    const t0 = Date.now();
    let last = null;
    while (Date.now() - t0 < minutes * 60_000) {
      last = (await find()).data?.data?.network;
      if (last?.answer === want)
        return { ok: true, secs: Math.round((Date.now() - t0) / 1000), last };
      await new Promise((r) => setTimeout(r, 15_000));
    }
    return { ok: false, secs: minutes * 60, last };
  };
  const minutes = Number(process.env.VAULT_MATRIX_NAME_WAIT_MIN || 12);
  const onNet = await waitNetwork("holder", minutes);
  record(
    `the identity network alone names A as the holder (budget ${minutes} min)`,
    onNet.ok && onNet.last?.did === A.did,
    `${onNet.secs} s, last ${JSON.stringify(onNet.last)}`,
  );
  const me = await vaultFetch(a, "/dev/find-person", {
    method: "POST",
    body: { who: name },
  });
  record(
    "A looking itself up is told it is them",
    me.data?.data?.person?.is_me === true,
    JSON.stringify(me.data?.data?.person || {}).slice(0, 160),
  );

  // The switch off: the statement is released on the network; the card stays.
  const off = await vaultFetch(a, "/dev/findable", {
    method: "POST",
    body: { on: false },
  });
  record(
    'A turns "people can find me by my username" off',
    off.data?.data?.on === false,
    JSON.stringify(off.data),
  );
  if (onNet.ok) {
    const gone = await waitNetwork("nobody", minutes);
    record(
      `the network stops naming a holder (budget ${minutes} min)`,
      gone.ok,
      `${gone.secs} s, last ${JSON.stringify(gone.last)}`,
    );
  } else {
    record(
      "the network stops naming a holder - skipped, it never named one",
      false,
    );
  }
  const kept = await vaultFetch(a, "/dev/findable");
  record(
    "the choice is kept",
    kept.data?.data?.on === false && kept.data?.data?.name === name,
    JSON.stringify(kept.data?.data),
  );
}

// ── Agreement leg (--phase=agreement) ────────────────────────────────────
// Two FRESH instances on staging, each a throwaway identity, doing what the
// Agreements pages do through the same commands (/dev/agreement). Everything
// crosses the real mailbox and the real database: a stranger's request and a
// block; send, "Delivered", a signature coming back; the count of signatures;
// the seal and the proof; decline; withdraw; a link; a saved file; and the
// end of the month's signatures, with and without the maker's cover.
/**
 * A team whose agreement says what changes later (MATRIX_PHASE=stage
 * scripts/matrix-devices.sh, two fresh instances). A starts a team it
 * owns, with B a member, and says that once the owner confirms something
 * everyone runs the team together. B reads that before signing. B cannot
 * confirm it; A does, and both Vaults then read the later rules in force
 * and what the history says brought them.
 */
// A date and a wait rest on the network's nodes, not on a Vault's own
// clock: two FRESH instances on staging, whose nodes hold what they are
// asked every ten minutes, so this leg takes most of an hour.
async function runTimeLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=time needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  const stamp = Date.now();
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-time-${randomHash().slice(0, 12)}!`,
        email: `matrix-time-${tag}-${stamp}@example.com`,
        display_name: `Matrix Time ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `conductor ready after ${tag.toUpperCase()}`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const short = (v) => JSON.stringify(v ?? null).slice(0, 300);
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", {
      method: "POST",
      body,
    });
    return {
      ok: r.status === 200,
      data: r.data?.data,
      why: r.data?.description || "",
    };
  };
  const rowOf = async (port, key) =>
    ((await ag(port, { do: "list" })).data || []).find(
      (row) => row.key === key,
    );
  const until = async (test, secs = 90, every = 3000) => {
    const t0 = Date.now();
    for (;;) {
      await ag(a, { do: "round" });
      await ag(b, { do: "round" });
      const got = await test();
      if (got)
        return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, every));
    }
  };
  // The start of today, UTC: a date that has come by any honest clock.
  const date = Math.floor(Date.now() / 86400000) * 86400000;
  const started = await ag(a, {
    do: "team-new",
    title: "Dated Co",
    people: [B.did],
    setup: {
      kind: "owner",
      is_a: "a cooperative",
      remove: "any_owner",
      added: "team_keeps_and_copy",
      successor: null,
      after_days: 30,
      pause: "every_person",
      later: { when: "date", date, people: null, what: null },
    },
  });
  record(
    "A starts a team it owns, which everyone runs from a date",
    started.ok && /^[0-9a-f]{64}$/.test(started.data?.key || ""),
    `${started.why} ${short(started.data)}`,
  );
  const team = started.data?.key;
  if (!team) return;
  const arrived = await until(async () => rowOf(b, team));
  const joined = arrived.ok
    ? await ag(b, { do: "act", key: team, act: "sign" })
    : { ok: false, why: "never arrived" };
  record(
    "B signs it: the team exists",
    joined.ok && joined.data?.state === "in_force",
    `${joined.why} ${joined.data?.state}`,
  );
  const teamOn = async (port) =>
    ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === team);
  const homeA = await until(async () => {
    const t = await teamOn(a);
    return t?.home && t.founding_in_home && t.handed_to?.includes(B.did)
      ? t
      : null;
  }, 240);
  const homeB = await until(async () => {
    const t = await teamOn(b);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 600);
  record(
    "both Vaults are in the team's home",
    homeA.ok && homeB.ok,
    `${homeA.secs} s ${homeB.secs} s ${short(homeB.got || (await teamOn(b)))}`,
  );
  if (!homeA.ok || !homeB.ok) return;
  const lb = homeB.got.later?.[0];
  record(
    "the stage is to come, on a date, and B is a member",
    lb?.state === "to_come" &&
      lb.when === "date" &&
      !homeB.got.i_may?.includes("change_agreement"),
    `${short(lb)} ${short(homeB.got.i_may)}`,
  );

  // B says the date has come. Its own clock decides nothing: the change is
  // signed and waits for the nodes' time, and is placed once that is in
  // the home. The date is past, so either Vault may have said it by itself
  // first; saying it by hand then gives that change, not a second one.
  // Each Vault says it once at most: when A's own reaches B only after B
  // has said it, two wait, one from each, and the first placed is the one.
  const said = await ag(b, { do: "team-stage", team, event: lb?.id });
  const waitingB = await teamOn(b);
  const onePerPerson = (timing) =>
    timing?.length >= 1 &&
    timing.length <= 2 &&
    timing.every(
      (t) =>
        t.act === "happened" &&
        t.event === lb?.id &&
        [A.did, B.did].includes(t.by),
    ) &&
    new Set(timing.map((t) => t.by)).size === timing.length;
  record(
    "the date is said to have come, by B or by a Vault itself: one change from each at most is signed and waits for its time",
    said.ok &&
      onePerPerson(waitingB?.timing) &&
      waitingB.later?.[0]?.state === "to_come" &&
      waitingB.number === 0,
    `${said.why} ${short(said.data)} ${short(waitingB?.timing)}`,
  );
  // B is read again each round: A's own change may reach B after the
  // reading above, and then two wait on both.
  const seenA = await until(async () => {
    const t = await teamOn(a);
    const u = await teamOn(b);
    return t?.timing?.length >= 1 &&
      t.timing.length === u?.timing?.length
      ? t
      : null;
  }, 300);
  record(
    "A reads the same waiting, and nothing is in force on A either",
    seenA.ok &&
      onePerPerson(seenA.got.timing) &&
      seenA.got.later?.[0]?.state === "to_come",
    `${seenA.secs} s ${short(seenA.got?.timing)}`,
  );
  const inForceB = await until(
    async () => {
      const t = await teamOn(b);
      return t?.later?.[0]?.state === "in_force" ? t : null;
    },
    2400,
    20000,
  );
  record(
    "once both nodes have held it, B reads the stage in force",
    inForceB.ok &&
      inForceB.got.timing?.length === 0 &&
      inForceB.got.number === 1 &&
      inForceB.got.i_may?.includes("change_agreement"),
    `${inForceB.secs} s ${short(inForceB.got?.later?.[0] || (await teamOn(b))?.timing)}`,
  );
  if (!inForceB.ok) return;
  const inForceA = await until(async () => {
    const t = await teamOn(a);
    return t?.later?.[0]?.state === "in_force" ? t : null;
  }, 600);
  record(
    "A reads it in force from the proof in the team's home",
    inForceA.ok &&
      inForceA.got.number === 1 &&
      inForceA.got.timing?.length === 0,
    `${inForceA.secs} s ${short(inForceA.got?.later?.[0])}`,
  );

  // Everyone runs the team now. B begins the wait to replace A.
  const begun = await ag(b, {
    do: "team-change",
    team,
    change: { act: "replace_start", who: A.did },
  });
  const begunB = await teamOn(b);
  record(
    "B begins the wait to replace A: it has begun, and when is not known yet",
    begun.ok &&
      begun.data?.placed === true &&
      begunB?.replacing?.length === 1 &&
      begunB.replacing[0].owner === A.did &&
      begunB.replacing[0].began === null &&
      begunB.replacing[0].days === 30,
    `${begun.why} ${short(begun.data)} ${short(begunB?.replacing)}`,
  );
  const start = begunB?.replacing?.[0]?.start;
  if (!start) return;
  // Before its time is known the wait cannot be ended.
  const early = await ag(b, {
    do: "team-change",
    team,
    change: { act: "replace_finish", start },
  });
  const afterEarly = await teamOn(b);
  record(
    "ending it now is refused: the wait is not over",
    !early.ok &&
      /not over/.test(early.why || "") &&
      afterEarly?.number === 2 &&
      afterEarly.timing?.length === 0 &&
      afterEarly.members?.includes(A.did),
    `${early.why} ${short(early.data)} ${afterEarly?.number}`,
  );
  const timedB = await until(
    async () => {
      const t = await teamOn(b);
      return t?.replacing?.[0]?.began ? t : null;
    },
    2400,
    20000,
  );
  const wait = timedB.got?.replacing?.[0];
  record(
    "once both nodes have held its start and the note of A's own Vault that has seen it, B reads when the wait began and when it is over",
    timedB.ok &&
      wait.over_at === wait.began + 30 * 86400000 &&
      Math.abs(wait.began - Date.now()) < 3600000 &&
      wait.i_may_finish === true &&
      wait.i_may_cancel === false,
    `${timedB.secs} s ${short(wait)}`,
  );
  if (!timedB.ok) return;
  const timedA = await until(async () => {
    const t = await teamOn(a);
    return t?.replacing?.[0]?.began ? t : null;
  }, 600);
  record(
    "A reads the very same moment, and may cancel by acting",
    timedA.ok &&
      timedA.got.replacing[0].began === wait.began &&
      timedA.got.replacing[0].i_may_cancel === true &&
      timedA.got.replacing[0].i_may_finish === false,
    `${timedA.secs} s ${short(timedA.got?.replacing?.[0])} vs ${wait.began}`,
  );
  const stillEarly = await ag(b, {
    do: "team-change",
    team,
    change: { act: "replace_finish", start },
    note: "again",
  });
  const afterStill = await teamOn(b);
  record(
    "with the wait running, ending it is still refused",
    !stillEarly.ok &&
      /not over/.test(stillEarly.why || "") &&
      afterStill?.timing?.length === 0 &&
      afterStill.members?.includes(A.did),
    `${stillEarly.why} ${short(stillEarly.data)}`,
  );
  const cancelled = await ag(a, {
    do: "team-change",
    team,
    change: { act: "replace_cancel", start },
  });
  record(
    "A acts: the wait is cancelled",
    cancelled.ok &&
      cancelled.data?.placed === true &&
      (await teamOn(a))?.replacing?.length === 0,
    `${cancelled.why} ${short(cancelled.data)}`,
  );
  const goneB = await until(async () => {
    const t = await teamOn(b);
    return t?.replacing?.length === 0 ? t : null;
  }, 600);
  record(
    "B reads that no wait is running, and A is still in the team",
    goneB.ok && goneB.got.members?.includes(A.did),
    `${goneB.secs} s`,
  );
}

async function runStageLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=stage needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  const stamp = Date.now();
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-stage-${randomHash().slice(0, 12)}!`,
        email: `matrix-stage-${tag}-${stamp}@example.com`,
        display_name: `Matrix Stage ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `conductor ready after ${tag.toUpperCase()}`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const short = (v) => JSON.stringify(v ?? null).slice(0, 260);
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", {
      method: "POST",
      body,
    });
    return {
      ok: r.status === 200,
      data: r.data?.data,
      why: r.data?.description || "",
    };
  };
  const rowOf = async (port, key) =>
    ((await ag(port, { do: "list" })).data || []).find(
      (row) => row.key === key,
    );
  const until = async (test, secs = 90) => {
    const t0 = Date.now();
    for (;;) {
      await ag(a, { do: "round" });
      await ag(b, { do: "round" });
      const got = await test();
      if (got)
        return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, 3000));
    }
  };
  const says =
    "Once every holder of the role owner confirms that the run says so, everyone in the team runs it together.";
  const started = await ag(a, {
    do: "team-new",
    title: "Later Co",
    people: [B.did],
    setup: {
      kind: "owner",
      is_a: "a cooperative",
      remove: "any_owner",
      added: "team_keeps_and_copy",
      successor: null,
      after_days: 30,
      pause: "every_person",
      later: { when: "confirmed", people: null, what: "the run says so" },
    },
  });
  record(
    "A starts a team it owns and says what changes later",
    started.ok && /^[0-9a-f]{64}$/.test(started.data?.key || ""),
    `${started.why} ${short(started.data)}`,
  );
  const team = started.data?.key;
  if (!team) return;
  const arrived = await until(async () => rowOf(b, team));
  const reading = arrived.ok
    ? (await ag(b, { do: "open", key: team })).data
    : null;
  const written = reading?.detail?.team?.later;
  record(
    "B reads what changes later on the agreement before signing it",
    written?.length === 1 &&
      written[0].says === says &&
      written[0].state === "to_come",
    `${arrived.secs} s ${short(written)}`,
  );
  const joined = arrived.ok
    ? await ag(b, { do: "act", key: team, act: "sign" })
    : { ok: false, why: "never arrived" };
  record(
    "B signs it: the team exists",
    joined.ok && joined.data?.state === "in_force",
    `${joined.why} ${joined.data?.state}`,
  );
  const teamOn = async (port) =>
    ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === team);
  const homeA = await until(async () => {
    const t = await teamOn(a);
    return t?.home && t.founding_in_home && t.handed_to?.includes(B.did)
      ? t
      : null;
  }, 240);
  const homeB = await until(async () => {
    const t = await teamOn(b);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 600);
  record(
    "both Vaults are in the team's home",
    homeA.ok && homeB.ok,
    `${homeA.secs} s ${homeB.secs} s ${short(homeB.got || (await teamOn(b)))}`,
  );
  if (!homeA.ok || !homeB.ok) return;
  const [la, lb] = [homeA.got.later?.[0], homeB.got.later?.[0]];
  record(
    "A, the owner, can confirm it; B reads that A can",
    la?.state === "to_come" &&
      la.i_can_confirm === true &&
      lb?.state === "to_come" &&
      lb.i_can_confirm === false &&
      lb.can_confirm?.length === 1 &&
      lb.can_confirm[0] === A.did,
    `${short(la)} ${short(lb)}`,
  );
  record(
    "before it, B holds what a member holds",
    homeB.got.is_a === "a cooperative" &&
      !homeB.got.i_may?.includes("change_agreement"),
    short(homeB.got.i_may),
  );
  // The owner changes how the team works. Under the agreement as it stands the owner's signature is enough.
  const openA = (await ag(a, { do: "team-change-open", team })).data;
  const openB = await ag(b, { do: "team-change-open", team });
  record(
    "A opens Change with the answers the team has now; B, a member, is offered none",
    openA?.setup?.kind === "owner" &&
      openA.setup.after_days === 30 &&
      openA.setup.everyone_signs === false &&
      openA.steps?.length === 1 &&
      openA.steps[0].says === says &&
      openA.successors?.[0] === B.did &&
      openB.ok &&
      openB.data === null,
    `${short(openA)} ${openB.why} ${short(openB.data)}`,
  );
  const keep = (openA?.steps || []).map((step) => step.id);
  const same = await ag(a, {
    do: "team-change-preview",
    team,
    setup: openA?.setup,
    keep,
  });
  record(
    "the same answers change nothing",
    !same.ok &&
      /Nothing is changed yet/.test(`${same.why} ${short(same.data)}`),
    `${same.why} ${short(same.data)}`,
  );
  const first = {
    ...(openA?.setup || {}),
    after_days: 90,
    everyone_signs: true,
  };
  const preview = (
    await ag(a, { do: "team-change-preview", team, setup: first, keep })
  ).data;
  record(
    "before signing, A reads what the new version would say and no longer say",
    preview?.now?.some((line) => /after 90 days/.test(line)) &&
      preview.now.some((line) =>
        /signature of every person in the team/.test(line),
      ) &&
      preview.before?.some((line) => /after 30 days/.test(line)) &&
      !preview.now.concat(preview.before).includes(says),
    short(preview),
  );
  const changed1 = await ag(a, {
    do: "team-change-agreement",
    team,
    setup: first,
    keep,
  });
  record(
    "A signs the change, and it holds at once",
    changed1.ok && changed1.data?.placed === true,
    `${changed1.why} ${short(changed1.data)}`,
  );
  const readB = await until(async () => {
    const t = await teamOn(b);
    return t?.history?.[0]?.act === "change_agreement" ? t : null;
  }, 600);
  record(
    "B's Vault reads the new version, what it changed, and the step still to come",
    readB.ok &&
      readB.got.history[0].changed?.now?.some((line) =>
        /after 90 days/.test(line),
      ) &&
      readB.got.later?.[0]?.state === "to_come" &&
      readB.got.later[0].says === says,
    `${readB.secs} s ${short(readB.got?.history?.[0])}`,
  );
  // From now on a new version takes every person's signature: A's is not enough.
  const second = { ...first, pause: "owners" };
  const changed2 = await ag(a, {
    do: "team-change-agreement",
    team,
    setup: second,
    keep,
  });
  const waitsA = ((await teamOn(a))?.changes || []).find(
    (change) => change.act === "change_agreement",
  );
  record(
    "A signs a second change: it waits for B, and A reads that it does",
    changed2.ok &&
      changed2.data?.placed === false &&
      waitsA?.must_sign?.length === 1 &&
      waitsA.must_sign[0] === B.did &&
      waitsA.changed?.now?.length > 0,
    `${changed2.why} ${short(changed2.data)} ${short(waitsA)}`,
  );
  const askedB = await until(
    async () =>
      ((await teamOn(b))?.changes || []).find(
        (change) =>
          change.act === "change_agreement" &&
          change.must_sign?.includes(B.did),
      ) || null,
    600,
  );
  record(
    "B is asked to sign it and reads what it changes",
    askedB.ok &&
      askedB.got.changed?.now?.some((line) => /pause an AI/.test(line)),
    `${askedB.secs} s ${short(askedB.got)}`,
  );
  const signedB = askedB.ok
    ? await ag(b, { do: "team-sign", team, proposal: askedB.got.proposal })
    : { ok: false, why: "never asked" };
  record(
    "B signs it, and it holds",
    signedB.ok && signedB.data?.placed === true,
    `${signedB.why} ${short(signedB.data)}`,
  );
  const twiceA = await until(async () => {
    const t = await teamOn(a);
    return t?.number === 2 && t.history?.[0]?.act === "change_agreement"
      ? t
      : null;
  }, 600);
  const reopened = (await ag(a, { do: "team-change-open", team })).data;
  record(
    "A's Vault reads both versions in the history, and Change opens with the new answers",
    twiceA.ok &&
      reopened?.setup?.after_days === 90 &&
      reopened.setup.everyone_signs === true &&
      reopened.setup.pause === "owners" &&
      reopened.steps?.length === 1,
    `${twiceA.secs} s ${short(reopened?.setup)}`,
  );
  const numberBefore = (await teamOn(a))?.number;
  const tryB = await ag(b, { do: "team-stage", team, event: lb?.id });
  const stillA = await until(async () => null, 20);
  const afterTry = await teamOn(a);
  record(
    "B saying it has happened brings nothing into force",
    afterTry?.later?.[0]?.state === "to_come" &&
      afterTry?.number === numberBefore &&
      !stillA.ok,
    `${tryB.why} ${short(tryB.data)} ${short(afterTry?.later?.[0]?.state)}`,
  );
  const confirmed = await ag(a, { do: "team-stage", team, event: la?.id });
  record(
    "A confirms it, and it is in the team's history at once",
    confirmed.ok && confirmed.data?.placed === true,
    `${confirmed.why} ${short(confirmed.data)}`,
  );
  const nowA = await teamOn(a);
  record(
    "A's Vault reads it in force, and the history says what it brought",
    nowA?.later?.[0]?.state === "in_force" &&
      nowA.history?.[0]?.act === "happened" &&
      nowA.history[0].brought === says,
    `${short(nowA?.later?.[0])} ${short(nowA?.history?.[0])}`,
  );
  const nowB = await until(async () => {
    const t = await teamOn(b);
    return t?.later?.[0]?.state === "in_force" ? t : null;
  }, 600);
  record(
    "B's Vault reads it in force, and B now runs the team with A",
    nowB.ok &&
      nowB.got.i_may?.includes("change_agreement") &&
      nowB.got.history?.[0]?.brought === says,
    `${nowB.secs} s ${short(nowB.got?.i_may)}`,
  );
}

/**
 * Asking someone to pause (MATRIX_PHASE=pause scripts/matrix-devices.sh):
 * A owns a team whose members hold a tool only its owners may pause. B, a
 * member, cannot pause it and asks; A's Vault shows the ask with B's
 * reason; A pauses; the ask is gone and B reads who paused it.
 */
// 2.0: a computer that keeps copies for a team. A and B found a team; B's
// Vault then gets a second identity, K, which is in no team. A adds K as a
// computer that keeps copies. K's Vault asks its person, joins the team's
// home from its seed alone, holds the team's records and can open none.
async function runKeeperLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=keeper needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  const stamp = Date.now();
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-keeper-${randomHash().slice(0, 12)}!`,
        email: `matrix-keeper-${tag}-${stamp}@example.com`,
        display_name: `Matrix Keeper ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `conductor ready after ${tag.toUpperCase()}`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const short = (v) => JSON.stringify(v ?? null).slice(0, 260);
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", {
      method: "POST",
      body,
    });
    return {
      ok: r.status === 200,
      data: r.data?.data,
      why: r.data?.description || "",
    };
  };
  const rowOf = async (port, key) =>
    ((await ag(port, { do: "list" })).data || []).find(
      (row) => row.key === key,
    );
  const until = async (test, secs = 90) => {
    const t0 = Date.now();
    for (;;) {
      await ag(a, { do: "round" });
      await ag(b, { do: "round" });
      const got = await test();
      if (got)
        return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, 3000));
    }
  };
  const started = await ag(a, {
    do: "team-new",
    title: "Copies Co",
    people: [B.did],
    setup: {
      kind: "owner",
      remove: "any_owner",
      added: "team_keeps_and_copy",
      successor: null,
      after_days: 30,
      pause: "owners",
    },
  });
  record(
    "A starts a team it owns",
    started.ok && /^[0-9a-f]{64}$/.test(started.data?.key || ""),
    `${started.why} ${short(started.data)}`,
  );
  const team = started.data?.key;
  if (!team) return;
  const arrived = await until(async () => rowOf(b, team));
  const joined = arrived.ok
    ? await ag(b, { do: "act", key: team, act: "sign" })
    : { ok: false, why: "never arrived" };
  record(
    "B signs it: the team exists",
    joined.ok && joined.data?.state === "in_force",
    `${arrived.secs} s ${joined.why} ${joined.data?.state}`,
  );
  const teamOn = async (port) =>
    ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === team);
  const homeA = await until(async () => {
    const t = await teamOn(a);
    return t?.home && t.founding_in_home && t.handed_to?.includes(B.did)
      ? t
      : null;
  }, 240);
  const homeB = await until(async () => {
    const t = await teamOn(b);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 600);
  record(
    "both Vaults are in the team's home",
    homeA.ok && homeB.ok,
    `${homeA.secs} s ${homeB.secs} s`,
  );
  if (!homeA.ok || !homeB.ok) return;

  // B, a member, cannot add a computer: only those who may add members do.
  const fromB = await ag(b, {
    do: "team-add-keeper",
    team,
    who: "did:key:z6MkhaXgBZDvotDkL5257faiztiGiC2QtKLGpbnnEGta2doK",
  });
  record(
    "B, a member, cannot add a computer that keeps copies",
    !fromB.ok,
    `${fromB.why} ${short(fromB.data)}`,
  );

  // B's Vault gets a second identity, K, in no team: the computer.
  await vaultFetch(b, "/dev/lock", { method: "POST" });
  const K = await make(b, "k");
  if (!K) return;
  record(
    "K is another identity than A and B",
    !!K.did && K.did !== A.did && K.did !== B.did,
    short(K.did),
  );
  const before = await ag(b, { do: "team-kept" });
  record(
    "nobody has asked K to keep copies",
    before.ok && before.data?.length === 0,
    `${before.why} ${short(before.data)}`,
  );

  const added = await ag(a, { do: "team-add-keeper", team, who: K.did });
  record("A adds K as a computer that keeps copies", added.ok, added.why);
  const shown = await until(async () => {
    const t = await teamOn(a);
    return (t?.people || []).find((p) => p.did === K.did) || null;
  }, 120);
  record(
    "A's team lists K as a computer that keeps copies, with no role, added by A",
    shown.ok &&
      shown.got.keeper === true &&
      shown.got.ai === false &&
      shown.got.roles.length === 0 &&
      shown.got.added_by === A.did,
    `${shown.secs} s ${short(shown.got)}`,
  );
  const asked = await until(async () => {
    const list = (await ag(b, { do: "team-kept" })).data || [];
    return list.find((k) => k.team === team) || null;
  }, 240);
  record(
    "K's Vault is asked, by A, and keeps nothing before its person answers",
    asked.ok &&
      asked.got.by === A.did &&
      asked.got.agreed === false &&
      asked.got.records === 0,
    `${asked.secs} s ${short(asked.got)}`,
  );
  if (!asked.ok) return;
  const yes = await ag(b, {
    do: "team-keep-answer",
    team,
    by: A.did,
    yes: true,
  });
  record("K's person says yes", yes.ok, yes.why);
  const mine = await ag(a, { do: "team-home-count", team });
  const holds = await until(async () => {
    const k = ((await ag(b, { do: "team-kept" })).data || []).find(
      (k) => k.team === team,
    );
    return k?.agreed && k.records >= (mine.data?.records || 1) ? k : null;
  }, 600);
  record(
    "K holds the records of the team's home that A holds",
    mine.ok && mine.data?.records > 0 && holds.ok,
    `${holds.secs} s A ${mine.data?.records} K ${holds.got?.records ?? short((await ag(b, { do: "team-kept" })).data)}`,
  );
  const kTeams = await ag(b, { do: "teams" });
  const kList = await rowOf(b, team);
  record(
    "K is in no team and reads none of it: its Vault lists no team and no agreement",
    kTeams.ok && (kTeams.data || []).length === 0 && !kList,
    `${short(kTeams.data)} ${short(kList)}`,
  );
  // The same computer is not added a second time.
  const more = await ag(a, { do: "team-add-keeper", team, who: K.did });
  record(
    "K is not added twice",
    !more.ok && /already in the team/.test(more.why),
    more.why,
  );
  // K's person stops: the ask is forgotten and nothing is kept.
  const stop = await ag(b, {
    do: "team-keep-answer",
    team,
    by: A.did,
    yes: false,
  });
  const after = await until(async () => {
    const list = (await ag(b, { do: "team-kept" })).data;
    return list && list.length === 0 ? list : null;
  }, 60);
  record(
    "K's person stops: this computer keeps nothing for the team",
    stop.ok && after.ok,
    `${stop.why} ${short(after.got)}`,
  );
  const nothing = await ag(b, {
    do: "team-keep-answer",
    team,
    by: A.did,
    yes: true,
  });
  record("there is nothing left to say yes to", !nothing.ok, nothing.why);
  // Only whoever added the computer sends it the home again; then it is asked afresh.
  const notB = await ag(b, { do: "team-keeper-again", team, who: K.did });
  const againA = await ag(a, { do: "team-keeper-again", team, who: K.did });
  const reasked = againA.ok
    ? await until(async () => {
        const list = (await ag(b, { do: "team-kept" })).data || [];
        return list.find((k) => k.team === team && !k.agreed) || null;
      }, 240)
    : { ok: false, secs: 0 };
  record(
    "A sends the home again and K's person is asked afresh",
    !notB.ok && againA.ok && reasked.ok && reasked.got.records === 0,
    `${againA.why} ${reasked.secs} s ${short(reasked.got)}`,
  );
  // A removes K from the team.
  const removed = await ag(a, {
    do: "team-change",
    team,
    change: { act: "remove", member: K.did },
  });
  const gone = removed.ok
    ? await until(async () => {
        const t = await teamOn(a);
        return t && !(t.people || []).some((p) => p.did === K.did) ? t : null;
      }, 120)
    : { ok: false, secs: 0 };
  record(
    "A removes the computer from the team",
    removed.ok && gone.ok,
    `${removed.why} ${gone.secs} s`,
  );
}

async function runMembersLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=members needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  const stamp = Date.now();
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-members-${randomHash().slice(0, 12)}!`,
        email: `matrix-members-${tag}-${stamp}@example.com`,
        display_name: `Matrix Members ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `conductor ready after ${tag.toUpperCase()}`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const short = (v) => JSON.stringify(v ?? null).slice(0, 260);
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", {
      method: "POST",
      body,
    });
    return {
      ok: r.status === 200,
      data: r.data?.data,
      why: r.data?.description || "",
    };
  };
  const rowOf = async (port, key) =>
    ((await ag(port, { do: "list" })).data || []).find(
      (row) => row.key === key,
    );
  const until = async (test, secs = 90) => {
    const t0 = Date.now();
    for (;;) {
      await ag(a, { do: "round" });
      await ag(b, { do: "round" });
      const got = await test();
      if (got)
        return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, 3000));
    }
  };
  const started = await ag(a, {
    do: "team-new",
    title: "Notice Co",
    people: [B.did],
    setup: {
      kind: "owner",
      remove: "any_owner",
      added: "team_keeps_and_copy",
      successor: null,
      after_days: 30,
      pause: "owners",
    },
  });
  record(
    "A starts a team it owns, with B as a member",
    started.ok && /^[0-9a-f]{64}$/.test(started.data?.key || ""),
    `${started.why} ${short(started.data)}`,
  );
  const team = started.data?.key;
  if (!team) return;
  const arrived = await until(async () => rowOf(b, team));
  const joined = arrived.ok
    ? await ag(b, { do: "act", key: team, act: "sign" })
    : { ok: false, why: "never arrived" };
  record(
    "B signs it: the team exists",
    joined.ok && joined.data?.state === "in_force",
    `${arrived.secs} s ${joined.why} ${joined.data?.state}`,
  );
  const teamOn = async (port) =>
    ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === team);
  const personOn = async (port, did) =>
    ((await teamOn(port))?.people || []).find((p) => p.did === did);
  const homeA = await until(async () => {
    const t = await teamOn(a);
    return t?.home && t.founding_in_home && t.handed_to?.includes(B.did)
      ? t
      : null;
  }, 240);
  const homeB = await until(async () => {
    const t = await teamOn(b);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 600);
  record(
    "both Vaults are in the team's home",
    homeA.ok && homeB.ok,
    `${homeA.secs} s ${homeB.secs} s`,
  );
  if (!homeA.ok || !homeB.ok) return;

  // B is the person the agreement names to take over, so B cannot be
  // suspended: A is told why at once, and nothing is left waiting.
  // (Two Vaults cannot show a suspension that holds: of two people one
  // is always named to take over or one of a pair.)
  const suspended = await ag(a, {
    do: "team-change",
    team,
    change: { act: "suspend", member: B.did },
  });
  const afterRefusal = await teamOn(a);
  record(
    "A cannot suspend B, who is named to take over: A is told why, and no change is left waiting",
    !suspended.ok &&
      /names them to take over/.test(suspended.why || "") &&
      !(afterRefusal?.changes || []).some((c) => c.act === "suspend") &&
      !((afterRefusal?.people || []).find((p) => p.did === B.did)?.suspended),
    `${suspended.why} ${short(suspended.data)} ${short(afterRefusal?.changes)}`,
  );

  // Notice before a removal: the team sets it, then a removal waits with its reason.
  const rulesOn = async (port) => (await ag(port, { do: "team-rules", team })).data;
  const before = await rulesOn(a);
  const set = await ag(a, {
    do: "team-rule-change",
    team,
    version: before?.version,
    edits: [{ rule: "removal_notice", value: 7 }],
  });
  record("A proposes 7 days of notice before a removal", set.ok, `${set.why} ${short(set.data)}`);
  if (!set.ok) return;
  if (set.data?.placed === false) {
    const waits = await until(async () => (await teamOn(b))?.changes?.find((c) => c.act === "change_agreement"), 600);
    const signs = waits.ok ? await ag(b, { do: "team-sign", team, proposal: waits.got.proposal }) : { ok: false, why: "never seen" };
    record("B, who must sign a new version, signs it", signs.ok, signs.why);
  }
  const noticeA = await until(async () => {
    const r = await rulesOn(a);
    return r?.answers?.removal_notice === 7 ? r : null;
  }, 600);
  const noticeB = await until(async () => {
    const t = await teamOn(b);
    return t?.removal_notice_days === 7 ? t : null;
  }, 600);
  record(
    "the team's rules say a removal is shown for 7 days first, on both Vaults",
    noticeA.ok && noticeB.ok,
    `${noticeA.secs} s ${noticeB.secs} s ${short(noticeA.got?.sentences?.find((s) => s.id === "removal_notice"))}`,
  );
  if (!noticeA.ok || !noticeB.ok) return;
  const reason = "Has not taken part for a year.";
  const removal = await ag(a, {
    do: "team-change",
    team,
    change: { act: "remove", member: B.did },
    note: reason,
  });
  record(
    "A removes B with a reason: it is not made at once",
    removal.ok && removal.data?.placed === false,
    `${removal.why} ${short(removal.data)}`,
  );
  const waiting = await until(async () => {
    const c = (await teamOn(b))?.changes?.find((c) => c.act === "remove");
    return c?.shown?.state === "shown" ? c : null;
  }, 600);
  record(
    "B's Vault shows the removal waiting, for 7 days, with A's reason",
    waiting.ok && waiting.got.shown.days === 7 && waiting.got.note === reason && waiting.got.by === A.did,
    `${waiting.secs} s ${short(waiting.got)}`,
  );
  const stillIn = await teamOn(b);
  record(
    "B is in the team meanwhile, on both Vaults",
    stillIn?.in_team === true && !!(await personOn(a, B.did)),
    short(stillIn?.in_team),
  );
  const objected = waiting.ok
    ? await ag(b, { do: "team-change-object", team, proposal: waiting.got.proposal })
    : { ok: true, why: "never shown" };
  record(
    "an objection does not hold a removal: it is refused",
    !objected.ok,
    `${objected.why} ${short(objected.data)}`,
  );
  // Notice before leaving: the team asks every person for it, and that
  // takes every person's signature.
  const forLeaving = await ag(a, {
    do: "team-rule-change",
    team,
    version: (await rulesOn(a))?.version,
    edits: [{ rule: "leave_notice", value: { days: 7 } }],
  });
  record("A proposes 7 days of notice before leaving", forLeaving.ok && forLeaving.data?.placed === false, `${forLeaving.why} ${short(forLeaving.data)}`);
  if (!forLeaving.ok) return;
  const asked = await until(async () => (await teamOn(b))?.changes?.find((c) => c.act === "change_agreement"), 600);
  const agreed = asked.ok ? await ag(b, { do: "team-sign", team, proposal: asked.got.proposal }) : { ok: false, why: "never seen" };
  record("B, who would owe the notice, signs the new version", agreed.ok, `${asked.secs} s ${agreed.why}`);
  const owesB = await until(async () => {
    const t = await teamOn(b);
    return t?.i_owe_notice === 7 ? t : null;
  }, 600);
  const owesA = await until(async () => {
    const t = await teamOn(a);
    return t?.i_owe_notice === 7 ? t : null;
  }, 600);
  record("each Vault says its person owes 7 days of notice", owesA.ok && owesB.ok, `${owesA.secs} s ${owesB.secs} s`);
  if (!owesB.ok) return;
  const early = await ag(b, { do: "team-change", team, change: { act: "leave" } });
  record(
    "B leaving with no notice given is refused, and told to say so first",
    !early.ok && /7 days of notice/.test(early.why || "") && (await teamOn(b))?.in_team === true,
    `${early.why} ${short(early.data)}`,
  );
  const says = await ag(b, { do: "team-change", team, change: { act: "notice" } });
  record("B says they will leave", says.ok && says.data?.placed !== false, `${says.why} ${short(says.data)}`);
  const noticeOf = async (port) => ((await teamOn(port))?.notices || []).find((n) => n.who === B.did);
  // The day shows once the Vaults of two people have seen the notice
  // and the nodes have timed what each wrote, so it takes a few rounds.
  const dated = async (port) => {
    const n = await noticeOf(port);
    return n?.from ? n : null;
  };
  const seenA = await until(async () => dated(a), 900);
  const seenB = await until(async () => dated(b), 900);
  const week = 7 * 86400000;
  record(
    "both Vaults show B's notice, with the day B can leave from, 7 days on",
    seenA.ok && seenB.ok && seenA.got.days === 7 && seenA.got.from === seenB.got.from && Math.abs(seenA.got.from - Date.now() - week) < 3600000 && seenA.got.until > seenA.got.from,
    `${seenA.secs} s ${seenB.secs} s ${short(seenA.got)}`,
  );
  const back = await ag(b, { do: "team-change", team, change: { act: "notice_back" } });
  record("B takes it back", back.ok, `${back.why} ${short(back.data)}`);
  const goneA = await until(async () => !(await noticeOf(a)), 600);
  const goneB = await until(async () => !(await noticeOf(b)), 600);
  record(
    "no notice stands on either Vault, and B is still in the team",
    goneA.ok && goneB.ok && (await teamOn(b))?.in_team === true,
    `${goneA.secs} s ${goneB.secs} s`,
  );
  // A rule that takes the other person's signature, signed by B.
  const ruled = async (what, edits) => {
    const asks = await ag(a, { do: "team-rule-change", team, version: (await rulesOn(a))?.version, edits });
    record(`A proposes ${what}`, asks.ok, `${asks.why} ${short(asks.data)}`);
    if (!asks.ok) return false;
    if (asks.data?.placed === false) {
      const seen = await until(async () => (await teamOn(b))?.changes?.find((c) => c.act === "change_agreement"), 600);
      const signs = seen.ok ? await ag(b, { do: "team-sign", team, proposal: seen.got.proposal }) : { ok: false, why: "never seen" };
      record(`B signs ${what}`, signs.ok, `${seen.secs} s ${signs.why}`);
      if (!signs.ok) return false;
    }
    return true;
  };
  // The team ends by itself: on a day, or after 5 days with fewer than 3
  // people. There are two, so the days start with the rule.
  const lastDay = new Date(Date.now() + 40 * 86400000).toISOString().slice(0, 10);
  if ((await ruled("an end for the team: a last day, or 5 days below 3 people", [{ rule: "team_ends", value: { on: lastDay, below: 3, after_days: 5 } }])) === false) return;
  const endsOn = async (port) => {
    const e = (await teamOn(port))?.team_ends;
    return e?.too_few_until ? e : null;
  };
  const endA = await until(async () => endsOn(a), NODES_TIME_SECS);
  const endB = await until(async () => endsOn(b), NODES_TIME_SECS);
  const fiveDays = 5 * 86400000;
  record(
    "both Vaults say the team has too few people, and the same day it ends, 5 days on",
    endA.ok && endB.ok && endA.got.too_few === true && endA.got.below === 3 && endA.got.people === 2 && endA.got.too_few_until === endB.got.too_few_until && Math.abs(endA.got.too_few_until - Date.now() - fiveDays) < 3600000 && endA.got.on > endA.got.too_few_until,
    `${endA.secs} s ${endB.secs} s ${short(endA.got)} ${short(endB.got)}`,
  );
  // Taken out again: the team goes on.
  if ((await ruled("no end for the team", [{ rule: "team_ends", value: "none" }])) === false) return;
  const onA = await until(async () => { const t = await teamOn(a); return t && !t.team_ends ? t : null; }, 600);
  const onB = await until(async () => { const t = await teamOn(b); return t && !t.team_ends ? t : null; }, 600);
  record("neither Vault shows an end for the team, and it has not ended", onA.ok && onB.ok && onA.got.in_team === true && onB.got.in_team === true, `${onA.secs} s ${onB.secs} s`);
  // Someone to settle a tie, picked from inside the team.
  if ((await ruled("A settles a tie after 3 days", [{ rule: "tie_breaker", value: { who: A.did, after_days: 3 } }])) === false) return;
  const tieOn = async (port) => {
    const t = (await teamOn(port))?.tie_breaker;
    return t?.who === A.did ? t : null;
  };
  const tieA = await until(async () => tieOn(a), 600);
  const tieB = await until(async () => tieOn(b), 600);
  record("both Vaults name A as the one who settles a tie, after 3 days", tieA.ok && tieB.ok && tieA.got.days === 3 && tieB.got.days === 3, `${tieA.secs} s ${tieB.secs} s ${short(tieA.got)}`);
  // Places in a role: one treasurer, and no second.
  const roles = [
    { rule: "roles.add", value: { name: "Treasurer", may: ["read", "contribute"] } },
    { rule: "roles.add", value: { name: "Secretary", may: ["read", "contribute"] } },
    { rule: "holders.treasurer", value: { at_least: null, at_most: 1 } },
    { rule: "needed.give_role", value: "more_than_half" },
  ];
  if ((await ruled("a treasurer (one at most), a secretary, and more than half of the owners for giving a role", roles)) === false) return;
  const hold = async (port, did, role) => until(async () => ((await personOn(port, did))?.roles || []).includes(role) || null, 900);
  // Gives a role; where the person it is for signs too, they do.
  const give = async (member, role) => {
    const gives = await ag(a, { do: "team-change", team, change: { act: "give_role", member, role } });
    if (gives.ok && gives.data?.placed === false && member === B.did) {
      const seen = await until(async () => (await teamOn(b))?.changes?.find((c) => c.proposal === gives.data.proposal), 600);
      const signs = seen.ok ? await ag(b, { do: "team-sign", team, proposal: gives.data.proposal }) : { ok: false, why: "never seen" };
      return { ...signs, why: `${gives.why} ${signs.why}` };
    }
    return gives;
  };
  const treasurer = await give(B.did, "treasurer");
  const treasurerA = await hold(a, B.did, "treasurer");
  const treasurerB = await hold(b, B.did, "treasurer");
  record("A makes B the treasurer, on both Vaults", treasurer.ok && treasurerA.ok && treasurerB.ok, `${treasurer.why} ${treasurerA.secs} s ${treasurerB.secs} s`);
  if (!treasurerA.ok) return;
  const second = await ag(a, { do: "team-change", team, change: { act: "give_role", member: A.did, role: "treasurer" } });
  record(
    "a second treasurer is refused: the role has room for 1, and nothing is left waiting",
    !second.ok && /has room for 1/.test(second.why || "") && !((await teamOn(a))?.changes || []).some((c) => c.act === "give_role") && !((await personOn(a, A.did))?.roles || []).includes("treasurer"),
    `${second.why} ${short(second.data)}`,
  );
  // A decision that stands at a tie: two owners, and one of them signed.
  const owner = await give(B.did, "owner");
  const ownerA = await hold(a, B.did, "owner");
  const ownerB = await hold(b, B.did, "owner");
  record("A makes B an owner too", owner.ok && ownerA.ok && ownerB.ok, `${owner.why} ${ownerA.secs} s ${ownerB.secs} s`);
  if (!ownerA.ok || !ownerB.ok) return;
  const asks = await ag(b, { do: "team-change", team, change: { act: "give_role", member: B.did, role: "secretary" } });
  record("B asks to be secretary too: one of two owners is not more than half, so it waits", asks.ok && asks.data?.placed === false, `${asks.why} ${short(asks.data)}`);
  if (!asks.ok) return;
  const tiedOn = async (port) => {
    const c = (await teamOn(port))?.changes?.find((c) => c.proposal === asks.data.proposal);
    return c?.tie?.from ? c : null;
  };
  const tiedA = await until(async () => tiedOn(a), NODES_TIME_SECS);
  const tiedB = await until(async () => tiedOn(b), NODES_TIME_SECS);
  const threeDays = 3 * 86400000;
  record(
    "both Vaults say it stands at a tie, that A can settle it, and the same day from which, 3 days on",
    tiedA.ok && tiedB.ok && tiedA.got.have === 1 && tiedA.got.needed === 2 && tiedA.got.tie.who === A.did && tiedA.got.tie.days === 3 &&
      tiedA.got.could_sign?.includes(A.did) && tiedA.got.tie.from === tiedB.got.tie.from && Math.abs(tiedA.got.tie.from - Date.now() - threeDays) < 3600000,
    `${tiedA.secs} s ${tiedB.secs} s ${short(tiedA.got?.tie)} ${short(tiedB.got?.tie)} ${short((await teamOn(a))?.changes)}`,
  );
  if (!tiedA.ok) return;
  // A is an owner as well as the one who settles ties, so A's signature
  // makes it two of two at once. (Settling after the days, with one
  // signature, takes days: the team library's own tests cover it.)
  const settles = await ag(a, { do: "team-sign", team, proposal: asks.data.proposal });
  const secretaryA = await hold(a, B.did, "secretary");
  const secretaryB = await hold(b, B.did, "secretary");
  record("A signs, which makes it both owners: B is secretary on both Vaults", settles.ok && secretaryA.ok && secretaryB.ok, `${settles.why} ${secretaryA.secs} s ${secretaryB.secs} s`);
}

async function runPauseLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=pause needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  const stamp = Date.now();
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-pause-${randomHash().slice(0, 12)}!`,
        email: `matrix-pause-${tag}-${stamp}@example.com`,
        display_name: `Matrix Pause ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `conductor ready after ${tag.toUpperCase()}`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const short = (v) => JSON.stringify(v ?? null).slice(0, 260);
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", {
      method: "POST",
      body,
    });
    return {
      ok: r.status === 200,
      data: r.data?.data,
      why: r.data?.description || "",
    };
  };
  const rowOf = async (port, key) =>
    ((await ag(port, { do: "list" })).data || []).find(
      (row) => row.key === key,
    );
  const until = async (test, secs = 90) => {
    const t0 = Date.now();
    for (;;) {
      await ag(a, { do: "round" });
      await ag(b, { do: "round" });
      const got = await test();
      if (got)
        return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, 3000));
    }
  };
  // The app's id in teams: its own for this run, since an id belongs to one registered app.
  const appId = `mx${randomHash().slice(0, 12)}`;
  const power = `app:${appId}:pin`;
  const started = await ag(a, {
    do: "team-new",
    title: "Tool Co",
    people: [B.did],
    setup: {
      kind: "owner",
      remove: "any_owner",
      added: "team_keeps_and_copy",
      successor: null,
      after_days: 30,
      pause: "owners",
    },
  });
  record(
    "A starts a team it owns, with no app in it yet",
    started.ok && /^[0-9a-f]{64}$/.test(started.data?.key || ""),
    `${started.why} ${short(started.data)}`,
  );
  const team = started.data?.key;
  if (!team) return;
  const arrived = await until(async () => rowOf(b, team));
  const joined = arrived.ok
    ? await ag(b, { do: "act", key: team, act: "sign" })
    : { ok: false, why: "never arrived" };
  record(
    "B signs it: the team exists",
    joined.ok && joined.data?.state === "in_force",
    `${arrived.secs} s ${joined.why} ${joined.data?.state}`,
  );
  const teamOn = async (port) =>
    ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === team);
  const homeA = await until(async () => {
    const t = await teamOn(a);
    return t?.home && t.founding_in_home && t.handed_to?.includes(B.did)
      ? t
      : null;
  }, 240);
  const homeB = await until(async () => {
    const t = await teamOn(b);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 600);
  record(
    "both Vaults are in the team's home",
    homeA.ok && homeB.ok,
    `${homeA.secs} s ${homeB.secs} s`,
  );
  if (!homeA.ok || !homeB.ok) return;
  // The owner adds an app: a new version of the agreement, in its own sentences.
  const notes = {
    app: appId,
    powers: [{ power, says: "Pin a note", who: "everyone" }],
  };
  const fromB = await ag(b, { do: "team-app-add", team, app: notes });
  record(
    "B, a member, cannot add an app to the team",
    !fromB.ok && /Only those who run the team/.test(fromB.why),
    `${fromB.why} ${short(fromB.data)}`,
  );
  // A registers an app with Flowsta, says what it lets people do in a
  // team, and connects it to their Vault: the Vault then offers it.
  const none = await ag(a, { do: "team-apps", team });
  record(
    "with no app connected, A is offered none to add",
    none.ok && none.data?.apps?.length === 0,
    `${none.why} ${short(none.data)}`,
  );
  const dev = async (path, method, token, body) => {
    const r = await fetch(`${API}${path}`, {
      method,
      headers: {
        "content-type": "application/json",
        ...(token ? { authorization: `Bearer ${token}` } : {}),
      },
      body: body ? JSON.stringify(body) : undefined,
    }).catch(() => null);
    return {
      status: r?.status ?? 0,
      data: r ? await r.json().catch(() => ({})) : {},
    };
  };
  const ch = await dev("/auth/vault/challenge", "POST", null, {
    client_id: "flowsta",
  });
  const signed = await vaultFetch(a, "/authenticate", {
    method: "POST",
    body: {
      app_name: "Flowsta",
      challenge: Buffer.from(ch.data?.challenge || "").toString("base64"),
      reason: "Sign in to Matrix",
    },
  });
  const tok = await dev("/auth/vault/token", "POST", null, {
    challenge: ch.data?.challenge,
    agent_pub_key: A.agent_pub_key,
    signature: signed.data?.signature,
  });
  const token = tok.data?.token;
  const made = await dev("/developer/apps", "POST", token, {
    name: "Matrix Notes",
    app_type: "holochain",
  });
  const declares = {
    format: "flowsta.app-team-powers.v1",
    app: appId,
    powers: [{ power, says: "Pin a note", suggest: "run" }],
  };
  const put = await dev(`/developer/apps/${made.data?.id}`, "PUT", token, {
    teamPowers: declares,
  });
  record(
    "A registers an app on staging and it says what it lets people do in a team",
    made.status === 201 && put.status === 200,
    `challenge ${ch.status}, token ${tok.status}, app ${made.status} ${short(made.data)}, declared ${put.status} ${short(put.data)}`,
  );
  const clientId = made.data?.clientId;
  const linkKeyRaw = crypto.randomBytes(39);
  [linkKeyRaw[0], linkKeyRaw[1], linkKeyRaw[2]] = [0x84, 0x20, 0x24];
  const link = await vaultFetch(a, "/link-identity", {
    method: "POST",
    origin: APP_ORIGIN,
    body: {
      app_name: "Matrix Notes",
      client_id: clientId,
      app_agent_pub_key: `u${linkKeyRaw.toString("base64url")}`,
    },
  });
  record(
    "the app connects to A's Vault",
    link.status === 200 && link.data?.success === true,
    `${link.status} ${short(link.data)}`,
  );
  const offered = await ag(a, { do: "team-apps", team });
  const offer = offered.data?.apps?.[0];
  record(
    "A's Vault offers the app for the team, each line held as the app suggests",
    offered.ok &&
      offered.data?.apps?.length === 1 &&
      offered.data?.everyone_runs === false &&
      offer?.name === "Matrix Notes" &&
      offer?.added === false &&
      offer?.setup?.app === appId &&
      offer?.setup?.powers?.length === 1 &&
      offer.setup.powers[0].power === power &&
      offer.setup.powers[0].says === "Pin a note" &&
      offer.setup.powers[0].who === "run",
    `${offered.why} ${short(offered.data)}`,
  );
  const toB = await ag(b, { do: "team-apps", team });
  record(
    "B, a member, is offered no app to add",
    toB.ok && toB.data?.apps?.length === 0,
    `${toB.why} ${short(toB.data)}`,
  );
  // A changes who holds it on the screen: everyone, not only those who run the team.
  const preview = await ag(a, { do: "team-app-preview", team, app: notes });
  record(
    "A reads what adding the app would change: who can do what in it, and who can pause it",
    preview.ok &&
      preview.data?.before?.length === 0 &&
      preview.data?.now?.length === 2 &&
      preview.data.now[0] ===
        `In the app ${appId}, everyone in the team can do this: "Pin a note" (${power}).` &&
      /Those who run the team can pause what an app does in it/.test(
        preview.data.now[1],
      ),
    `${preview.why} ${short(preview.data)}`,
  );
  const added = await ag(a, { do: "team-app-add", team, app: notes });
  record(
    "A adds the app: the new version holds at once",
    added.ok && added.data?.placed === true,
    `${added.why} ${short(added.data)}`,
  );
  const after = await ag(a, { do: "team-apps", team });
  record(
    "the app then shows as in the team, held as the agreement says",
    after.ok &&
      after.data?.apps?.[0]?.added === true &&
      after.data.apps[0].setup.powers[0].who === "everyone",
    `${after.why} ${short(after.data)}`,
  );
  // The app asks A's Vault which of A's teams use it: a no first, then a yes.
  const appAsks = async (port, deny) => {
    const r = await fetch(`http://127.0.0.1:${port}/teams`, {
      headers: {
        origin: APP_ORIGIN,
        ...(deny ? { "x-flowsta-test-deny": "1" } : {}),
      },
    }).catch(() => null);
    return {
      status: r?.status ?? 0,
      data: r ? await r.json().catch(() => null) : null,
    };
  };
  const refusedIt = await appAsks(a, true);
  record(
    "the app asks for A's teams and A says no: it is told nothing",
    refusedIt.status === 403 && refusedIt.data?.error === "user_denied",
    `${refusedIt.status} ${short(refusedIt.data)}`,
  );
  const spaceOn = async (port, which) => {
    const r = await fetch(`http://127.0.0.1:${port}/team-space`, {
      method: "POST",
      headers: { origin: APP_ORIGIN, "content-type": "application/json" },
      body: JSON.stringify({ team: which }),
    }).catch(() => null);
    return {
      status: r?.status ?? 0,
      data: r ? await r.json().catch(() => null) : null,
    };
  };
  const tooSoon = await spaceOn(a, team);
  record(
    "before A's yes the app gets no space in the team",
    tooSoon.status === 403 && tooSoon.data?.error === "teams_not_allowed",
    `${tooSoon.status} ${tooSoon.data?.error}`,
  );
  const told = await appAsks(a, false);
  const its = told.data?.teams?.[0];
  record(
    "A says yes: the app is told of the team, A's role and what A may do in it, and of nobody else",
    told.status === 200 &&
      told.data?.app === appId &&
      told.data?.teams?.length === 1 &&
      its?.team === team &&
      its?.title === "Tool Co" &&
      its?.ended === false &&
      JSON.stringify(its?.roles) === '["owner"]' &&
      JSON.stringify(its?.can) ===
        JSON.stringify([{ power, says: "Pin a note", how: "do" }]) &&
      its?.paused?.length === 0 &&
      JSON.stringify(Object.keys(its).sort()) ===
        '["can","contribute","ended","paused","read","roles","team","title"]' &&
      its.read === true &&
      its.contribute === true,
    `${told.status} ${short(told.data)}`,
  );
  const fromBs = await appAsks(b, false);
  record(
    "B's Vault, which the app is not connected to, tells it nothing",
    fromBs.status === 403 && fromBs.data?.error === "not_linked",
    `${fromBs.status} ${short(fromBs.data)}`,
  );
  // B connects the app too: each Vault makes the team's space for the
  // app by itself, and they are the same space.
  const linkKeyB = crypto.randomBytes(39);
  [linkKeyB[0], linkKeyB[1], linkKeyB[2]] = [0x84, 0x20, 0x24];
  const linkB = await vaultFetch(b, "/link-identity", {
    method: "POST",
    origin: APP_ORIGIN,
    body: {
      app_name: "Matrix Notes",
      client_id: clientId,
      app_agent_pub_key: `u${linkKeyB.toString("base64url")}`,
    },
  });
  const toldB = await until(async () => {
    const r = await appAsks(b, false);
    return r.data?.teams?.length === 1 ? r : null;
  }, 300);
  record(
    "B connects the app and it is told of the team with B's role and what B may do",
    linkB.status === 200 &&
      toldB.ok &&
      JSON.stringify(toldB.got.data.teams[0].roles) === '["member"]' &&
      toldB.got.data.teams[0].can?.[0]?.power === power,
    `${linkB.status} ${toldB.secs} s ${short(toldB.got?.data)}`,
  );
  const [spaceA, spaceB] = [await spaceOn(a, team), await spaceOn(b, team)];
  record(
    "the team's space for the app is the same from both Vaults: a seed and a key",
    spaceA.status === 200 &&
      spaceB.status === 200 &&
      /^[0-9a-f]{64}$/.test(spaceA.data?.network_seed || "") &&
      Buffer.from(spaceA.data?.key || "", "base64").length === 32 &&
      spaceA.data.network_seed === spaceB.data?.network_seed &&
      spaceA.data.key === spaceB.data?.key &&
      spaceA.data.app === appId &&
      spaceA.data.generation === 1,
    `${spaceA.status} ${spaceB.status} gen ${spaceA.data?.generation} same seed ${spaceA.data?.network_seed === spaceB.data?.network_seed}`,
  );
  const elsewhere = await spaceOn(a, "uhCkkNoSuchTeam");
  record(
    "a team the app was not added to has no space for it",
    elsewhere.status === 404 && elsewhere.data?.error === "no_such_team",
    `${elsewhere.status} ${elsewhere.data?.error}`,
  );
  // The app asks A's Vault for a public date on 32 bytes of its own; B's
  // Vault, which was handed the seal, checks it against the public record.
  const sealOn = async (port, route, body, deny) => {
    const r = await fetch(`http://127.0.0.1:${port}/${route}`, {
      method: "POST",
      headers: {
        origin: APP_ORIGIN,
        "content-type": "application/json",
        ...(deny ? { "x-flowsta-test-deny": "1" } : {}),
      },
      body: JSON.stringify(body),
    }).catch(() => null);
    return {
      status: r?.status ?? 0,
      data: r ? await r.json().catch(() => null) : null,
    };
  };
  const dated = crypto.randomBytes(32).toString("hex");
  const sealNo = await sealOn(a, "seal", { hash: dated, now: true }, true);
  record(
    "the app asks A's Vault to seal something and A says no: nothing is sealed",
    sealNo.status === 403 && sealNo.data?.error === "user_denied",
    `${sealNo.status} ${short(sealNo.data)}`,
  );
  const notBytes = await sealOn(a, "seal", { hash: "abc" });
  record(
    "anything but 32 bytes is refused",
    notBytes.status === 400 && notBytes.data?.error === "invalid_request",
    `${notBytes.status} ${notBytes.data?.error}`,
  );
  const sealT0 = Date.now();
  let sealed = await sealOn(a, "seal", { hash: dated, now: true });
  const firstState = `${sealed.status} ${sealed.data?.state}`;
  while (
    sealed.status === 200 &&
    sealed.data?.state !== "sealed" &&
    Date.now() - sealT0 < 180000
  ) {
    await new Promise((r) => setTimeout(r, 5000));
    await ag(a, { do: "round" });
    sealed = await sealOn(a, "seal", { hash: dated });
  }
  const seal = sealed.data?.seal;
  record(
    "A says yes: the app's bytes are sealed on A's public record, and the app is handed the seal",
    sealed.status === 200 &&
      sealed.data?.state === "sealed" &&
      seal?.app === clientId &&
      seal?.hash === dated &&
      seal?.signer === A.did &&
      /^[0-9a-f]{64}$/.test(seal?.root || ""),
    `first ${firstState}, ${Math.round((Date.now() - sealT0) / 1000)} s, ${short(sealed.data)}`,
  );
  const sealAgain = await sealOn(a, "seal", { hash: dated, now: true });
  record(
    "asked again, the same seal comes back: nothing is sealed twice",
    sealAgain.status === 200 &&
      sealAgain.data?.seal?.root === seal?.root &&
      sealAgain.data?.seal?.sealed_at === seal?.sealed_at,
    `${sealAgain.status} ${sealAgain.data?.state}`,
  );
  const second = crypto.randomBytes(32).toString("hex");
  const paced = await sealOn(a, "seal", { hash: second, now: true });
  record(
    "a second 'now' straight after waits for the next record",
    paced.status === 200 && paced.data?.state === "waiting",
    `${paced.status} ${short(paced.data)}`,
  );
  if (seal) {
    // The public record is a network read, and a conductor's first ones can
    // take minutes: "not ready" means ask again shortly.
    let ownCheck = await sealOn(a, "seal-check", { seal });
    for (
      const stop = Date.now() + 300_000;
      ownCheck.status === 503 && Date.now() < stop;

    ) {
      await new Promise((r) => setTimeout(r, 5000));
      ownCheck = await sealOn(a, "seal-check", { seal });
    }
    record(
      "A's Vault checks the seal: A sealed these bytes, at the time the record states",
      ownCheck.status === 200 &&
        ownCheck.data?.app === clientId &&
        ownCheck.data?.hash === dated &&
        ownCheck.data?.sealed_by?.length === 1 &&
        ownCheck.data.sealed_by[0].did === A.did &&
        ownCheck.data.sealed_by[0].sealed_at === seal.sealed_at,
      `${ownCheck.status} ${short(ownCheck.data)}`,
    );
    const byB = await until(async () => {
      const r = await sealOn(b, "seal-check", { seal });
      return r.data?.sealed_by?.length ? r : null;
    }, 600);
    record(
      "B's Vault, handed the seal, reads the same from the public record",
      byB.ok &&
        byB.got.data.sealed_by[0].did === A.did &&
        byB.got.data.sealed_by[0].sealed_at === seal.sealed_at,
      `${byB.secs} s ${short(byB.got?.data)}`,
    );
    for (const [what, forged] of [
      ["other bytes", { ...seal, hash: second }],
      ["another app", { ...seal, app: `${clientId}x` }],
      ["another record", { ...seal, root: "11".repeat(32) }],
    ]) {
      const r = await sealOn(b, "seal-check", { seal: forged });
      record(
        `the seal said to be of ${what} is refused`,
        r.status === 400 && r.data?.error === "invalid_seal",
        `${r.status} ${short(r.data)}`,
      );
    }
  }
  // The same calls as an app makes them: through the JavaScript SDK as it
  // is built in the checkout beside this one, from Node, under the app's
  // origin. SDK_DIST names another build; SDK_LEG=0 leaves this out.
  const sdkFile =
    process.env.SDK_DIST ||
    new URL(
      "../../sdk-monorepo/packages/holochain/dist/index.mjs",
      import.meta.url,
    ).pathname;
  if (process.env.SDK_LEG !== "0") {
    const sdk = fs.existsSync(sdkFile)
      ? await import(sdkFile).catch(() => null)
      : null;
    record(
      "the JavaScript SDK is there to be used",
      !!sdk?.getFlowstaTeams && !!sdk?.sealWithFlowsta,
      sdkFile,
    );
    if (sdk?.getFlowstaTeams && sdk?.sealWithFlowsta) {
      const tried = async (fn) => {
        try {
          return { value: await fn() };
        } catch (error) {
          return { error: `${error?.code || error?.name}: ${error?.message}` };
        }
      };
      sdk.setVaultOrigin(APP_ORIGIN);
      const on = (port) => ({ clientId, ipcUrl: `http://127.0.0.1:${port}` });
      const sdkTeams = await tried(() => sdk.getFlowstaTeams(on(a)));
      const mine = sdkTeams.value?.teams?.find((t) => t.team === team);
      record(
        "through the SDK: A's teams with this app, A's role and what A may do",
        !!mine &&
          mine.roles?.includes("owner") &&
          mine.read === true &&
          mine.contribute === true &&
          mine.can?.some((can) => can.power === power),
        short(sdkTeams.value ?? sdkTeams.error),
      );
      const [sdkSpaceA, sdkSpaceB] = [
        await tried(() => sdk.getFlowstaTeamSpace({ ...on(a), team })),
        await tried(() => sdk.getFlowstaTeamSpace({ ...on(b), team })),
      ];
      record(
        "through the SDK: both members are given the same space, the one the route gives",
        /^[0-9a-f]{64}$/.test(sdkSpaceA.value?.networkSeed || "") &&
          sdkSpaceA.value.networkSeed === sdkSpaceB.value?.networkSeed &&
          sdkSpaceA.value.networkSeed === spaceA.data?.network_seed &&
          sdkSpaceA.value.key?.length === 32 &&
          Buffer.from(sdkSpaceA.value.key).equals(
            Buffer.from(sdkSpaceB.value?.key || []),
          ),
        `${sdkSpaceA.error || "A ok"}, ${sdkSpaceB.error || "B ok"}`,
      );
      const sdkChecked = await tried(() =>
        sdk.checkFlowstaTeam({
          ...on(b),
          team,
          who: [A.did, B.did, `did:flowsta:uhCAk${"x".repeat(48)}`],
        }),
      );
      record(
        "through the SDK: B's Vault says who is in the team and who may use the app's power",
        !!sdkChecked.value &&
          sdk.memberCanInTeam(sdkChecked.value, A.did, power) &&
          sdk.memberCanInTeam(sdkChecked.value, B.did, power) &&
          !sdk.memberCanInTeam(
            sdkChecked.value,
            `did:flowsta:uhCAk${"x".repeat(48)}`,
            power,
          ),
        short(sdkChecked.value ?? sdkChecked.error),
      );
      if (seal) {
        const sdkAsked = await tried(() =>
          sdk.sealWithFlowsta({ ...on(a), hash: Buffer.from(dated, "hex") }),
        );
        const sdkSeal = sdkAsked.value?.seal;
        let sdkCheck = await tried(() =>
          sdk.checkFlowstaSeal({ ...on(a), seal: sdkSeal }),
        );
        for (
          const stop = Date.now() + 300_000;
          /not_ready/.test(sdkCheck.error || "") && Date.now() < stop;

        ) {
          await new Promise((r) => setTimeout(r, 5000));
          sdkCheck = await tried(() =>
            sdk.checkFlowstaSeal({ ...on(a), seal: sdkSeal }),
          );
        }
        const forgedSdk = await tried(() =>
          sdk.checkFlowstaSeal({
            ...on(a),
            seal: { ...sdkSeal, hash: second },
          }),
        );
        record(
          "through the SDK: the bytes sealed before come back sealed, the seal checks out, a forged one is refused",
          sdkAsked.value?.sealed === true &&
            sdkSeal?.root === seal.root &&
            sdkCheck.value?.hash === dated &&
            sdkCheck.value?.sealedBy?.[0]?.did === A.did &&
            /invalid_seal/.test(forgedSdk.error || ""),
          `${short(sdkAsked.value ?? sdkAsked.error)} ${short(sdkCheck.value ?? sdkCheck.error)} ${forgedSdk.error}`,
        );
      }
      // The app connects again the way the SDK connects it: from then on
      // A's Vault answers this app only with the token it issued, which
      // the SDK keeps and sends by itself (in the address of a GET, in
      // the body of a POST).
      if (sdk.linkFlowstaIdentity && sdk.clearVaultLinkToken) {
        const appKey = `u${linkKeyRaw.toString("base64url")}`;
        const mine = { ...on(a), localAgentPubKey: appKey };
        const again = await tried(() =>
          sdk.linkFlowstaIdentity({ ...mine, appName: "Matrix Notes" }),
        );
        const bare = await vaultFetch(a, `/teams?client_id=${clientId}`, {
          origin: APP_ORIGIN,
        });
        const [tokTeams, tokSpace] = [
          await tried(() => sdk.getFlowstaTeams(mine)),
          await tried(() => sdk.getFlowstaTeamSpace({ ...mine, team })),
        ];
        record(
          "through the SDK with its token: the link asks for the token, a call without it is refused, and the SDK's own calls are answered as before",
          typeof again.value?.linkToken === "string" &&
            again.value.linkToken.length > 20 &&
            bare.status === 403 &&
            bare.data?.error === "link_token_required" &&
            tokTeams.value?.teams?.some((t) => t.team === team) &&
            tokSpace.value?.networkSeed === sdkSpaceA.value?.networkSeed,
          `${again.error || "linked"}, bare ${bare.status} ${bare.data?.error}, teams ${tokTeams.error || "ok"}, space ${tokSpace.error || "ok"}`,
        );
        sdk.clearVaultLinkToken(clientId, appKey);
        const forgot = await tried(() => sdk.getFlowstaTeams(mine));
        record(
          "through the SDK: once the app has lost its token it is refused, by name",
          /link_token_required/.test(forgot.error || ""),
          short(forgot.value ?? forgot.error),
        );
        // As it was for the rest of this leg: the routes are called bare.
        const back = await vaultFetch(a, "/link-identity", {
          method: "POST",
          origin: APP_ORIGIN,
          body: {
            app_name: "Matrix Notes",
            client_id: clientId,
            app_agent_pub_key: appKey,
          },
        });
        const bareAgain = await vaultFetch(a, `/teams?client_id=${clientId}`, {
          origin: APP_ORIGIN,
        });
        record(
          "connected again without asking for the token, the app is answered bare as before",
          back.status === 200 && bareAgain.status === 200,
          `${back.status} ${bareAgain.status} ${bareAgain.data?.error || ""}`,
        );
      }
      sdk.setVaultOrigin(null);
    }
  }
  const withA = await until(async () => {
    const t = await teamOn(a);
    return t?.works?.tools?.length ? t : null;
  }, 120);
  const withB = await until(async () => {
    const t = await teamOn(b);
    return t?.works?.tools?.length ? t : null;
  }, 600);
  record(
    "both Vaults read the app's tool in the team",
    withA.ok && withB.ok,
    `${withA.secs} s ${withB.secs} s`,
  );
  if (!withA.ok || !withB.ok) return;
  const [toolA, toolB] = [
    withA.got.works?.tools?.[0],
    withB.got.works?.tools?.[0],
  ];
  const what = toolB?.tool;
  record(
    "both read the tool, what it does in the agreement's words, and that A can pause it and B cannot",
    toolA?.i_can_pause === true &&
      toolB?.i_can_pause === false &&
      toolB?.can_pause?.length === 1 &&
      toolB.can_pause[0] === A.did &&
      toolB.parts?.[0]?.says === "Pin a note" &&
      toolB.paused_by === null,
    `${short(toolA)} ${short(toolB)}`,
  );
  const tryB = await ag(b, {
    do: "team-change",
    team,
    change: { act: "pause_tool", tool: what },
  });
  const afterTry = await teamOn(a);
  record(
    "B trying to pause it is refused and pauses nothing",
    !tryB.ok &&
      /cannot pause this/.test(tryB.why) &&
      afterTry?.works?.tools?.[0]?.paused_by === null &&
      afterTry?.number === 1,
    `${tryB.why} ${short(tryB.data)} ${afterTry?.number}`,
  );
  const selfA = await ag(a, {
    do: "team-ask-pause",
    team,
    what,
    why: "testing",
  });
  record(
    "A, who can pause it, is not offered asking",
    !selfA.ok && /pause this yourself/.test(selfA.why),
    `${selfA.why} ${short(selfA.data)}`,
  );
  const why = "it pins the wrong notes";
  const asked = await ag(b, { do: "team-ask-pause", team, what, why });
  record(
    "B asks A to pause it, with a reason",
    asked.ok,
    `${asked.why} ${short(asked.data)}`,
  );
  const seen = await until(async () => {
    const t = await teamOn(a);
    return t?.pause_asks?.length ? t : null;
  }, 300);
  const ask = seen.got?.pause_asks?.[0];
  record(
    "A's Vault shows the ask: who, what and why",
    seen.ok &&
      ask?.by === B.did &&
      ask.what === what &&
      ask.why === why &&
      ask.ai === false,
    `${seen.secs} s ${short(seen.got?.pause_asks)}`,
  );
  const paused = await ag(a, {
    do: "team-change",
    team,
    change: { act: "pause_tool", tool: what },
  });
  record(
    "A pauses it",
    paused.ok && paused.data?.placed === true,
    `${paused.why} ${short(paused.data)}`,
  );
  const toldPaused = await appAsks(a, false);
  record(
    "the app, asking again, is told its tool is paused in the team",
    toldPaused.status === 200 &&
      JSON.stringify(toldPaused.data?.teams?.[0]?.paused) ===
        JSON.stringify([what]),
    `${toldPaused.status} ${short(toldPaused.data)}`,
  );
  // The registration is this run's own: taken away again. From then the
  // Vault tells the app nothing, though the person's yes was given.
  await dev(`/developer/apps/${made.data?.id}`, "DELETE", token);
  const unregistered = await appAsks(a, false);
  record(
    "once the app is no longer registered, the Vault tells it of no team",
    unregistered.status === 400 &&
      unregistered.data?.error === "no_team_powers",
    `${unregistered.status} ${short(unregistered.data)}`,
  );
  const gone = await teamOn(a);
  record(
    "the ask is gone from A's Vault once it is paused",
    gone?.pause_asks?.length === 0 &&
      gone?.works?.tools?.[0]?.paused_by === A.did,
    `${short(gone?.pause_asks)} ${short(gone?.works?.tools?.[0]?.paused_by)}`,
  );
  const readB = await until(async () => {
    const t = await teamOn(b);
    return t?.works?.tools?.[0]?.paused_by === A.did ? t : null;
  }, 600);
  record(
    "B's Vault reads that A paused it",
    readB.ok,
    `${readB.secs} s ${short((await teamOn(b))?.works?.tools?.[0])}`,
  );
  const again = await ag(b, { do: "team-ask-pause", team, what, why });
  record(
    "asking again says it is paused already",
    !again.ok && /paused already/.test(again.why),
    `${again.why} ${short(again.data)}`,
  );
  const resumed = await ag(a, {
    do: "team-change",
    team,
    change: { act: "resume_tool", tool: what },
  });
  record(
    "A resumes it",
    resumed.ok && resumed.data?.placed === true,
    `${resumed.why} ${short(resumed.data)}`,
  );
  const readAgain = await until(async () => {
    const t = await teamOn(b);
    return t?.works?.tools?.[0]?.paused_by === null ? t : null;
  }, 600);
  record("B's Vault reads it resumed", readAgain.ok, `${readAgain.secs} s`);

  // A team's secret: named in the agreement, set by A who runs the team,
  // used by B in a program B's own Vault starts. The value is seen by
  // neither the program that asked nor the record.
  const TOOL_ORIGIN = "matrix-tool://app";
  const TOOL_TOKEN = "matrix-tool-token";
  // What was allowed the app counts for who shows the app's link token.
  const withToken = (body, origin = TOOL_ORIGIN) =>
    origin === TOOL_ORIGIN ? { ...body, link_token: TOOL_TOKEN } : body;
  for (const port of [a, b])
    await vaultFetch(port, "/dev/devices", {
      method: "POST",
      body: {
        op: "connect",
        client_id: `flowsta_app_${"7".repeat(64)}`,
        app_name: "Matrix Tool",
        origin: TOOL_ORIGIN,
        give_link_token: TOOL_TOKEN,
      },
    });
  const secretValue = `matrix-${crypto.randomBytes(12).toString("hex")}`;
  const named = await ag(a, {
    do: "team-secret-name",
    team,
    name: "deploy_key",
    who: "everyone",
  });
  const namedRun = await ag(a, {
    do: "team-secret-name",
    team,
    name: "prod_key",
    who: "run",
  });
  record(
    "A names two secrets in the team's agreement: one everyone may use, one for those who run the team",
    named.ok &&
      named.data?.placed === true &&
      namedRun.ok &&
      namedRun.data?.placed === true,
    `${named.why} ${short(named.data)} ${namedRun.why}`,
  );
  const secretsOn = async (port) =>
    (await ag(port, { do: "team-secrets", team })).data || [];
  const seenByB = await until(async () => {
    const list = await secretsOn(b);
    return list.length === 2 ? list : null;
  }, 600);
  record(
    "B's Vault reads both names, neither set yet",
    seenByB.ok && seenByB.got.every((one) => one.set === false),
    `${seenByB.secs} s ${short(seenByB.got)}`,
  );
  const setByB = await ag(b, {
    do: "team-secret-set",
    team,
    name: "deploy_key",
    value: "planted",
  });
  record(
    "B, a member, cannot set a secret",
    !setByB.ok && /does not let you set/.test(setByB.why),
    `${setByB.why}`,
  );
  const setA = await ag(a, {
    do: "team-secret-set",
    team,
    name: "deploy_key",
    value: secretValue,
  });
  const setProd = await ag(a, {
    do: "team-secret-set",
    team,
    name: "prod_key",
    value: `prod-${secretValue}`,
  });
  record(
    "A sets both values",
    setA.ok && setProd.ok,
    `${setA.why} ${setProd.why}`,
  );
  const heldByB = await until(async () => {
    const list = await secretsOn(b);
    const one = list.find((s) => s.name === "deploy_key");
    return one?.here ? list : null;
  }, 600);
  const prodOnB = heldByB.got?.find?.((s) => s.name === "prod_key");
  record(
    "B's Vault holds the value of the one B may use, and not the other's",
    heldByB.ok &&
      prodOnB?.i_can_use === false &&
      prodOnB?.here === false &&
      !JSON.stringify(heldByB.got).includes(secretValue),
    `${heldByB.secs} s ${short(heldByB.got)}`,
  );
  const runOn = async (port, body, { deny, origin = TOOL_ORIGIN } = {}) => {
    const r = await fetch(`http://127.0.0.1:${port}/team-secret/run`, {
      method: "POST",
      headers: {
        origin,
        "content-type": "application/json",
        ...(deny ? { "x-flowsta-test-deny": "1" } : {}),
      },
      body: JSON.stringify(withToken(body, origin)),
    }).catch(() => null);
    return {
      status: r?.status ?? 0,
      data: r ? await r.json().catch(() => null) : null,
    };
  };
  const script =
    'printf "%s " "${#DEPLOY_KEY}"; echo "key=$DEPLOY_KEY"; echo "to stderr $DEPLOY_KEY" >&2; exit 4';
  const runAsk = {
    team,
    secret: "deploy_key",
    command: ["sh", "-c", script],
    cwd: "/tmp",
  };
  const swapped = await runOn(b, {
    ...runAsk,
    env: { PATH: "/tmp/not-the-real-one" },
  });
  record(
    "a caller cannot set where programs are looked for: refused before B is asked",
    swapped.status === 400 && swapped.data?.error === "invalid_request",
    `${swapped.status} ${short(swapped.data)}`,
  );
  const fromWeb = await runOn(b, runAsk, { origin: APP_ORIGIN });
  record(
    "a web page cannot ask for a command to be run",
    fromWeb.status === 403 && fromWeb.data?.error === "not_for_web",
    `${fromWeb.status} ${fromWeb.data?.error}`,
  );
  const saidNo = await runOn(b, { ...runAsk, team: "tool co" }, { deny: true });
  record(
    "the team named by its title: B says no to the command, nothing runs",
    saidNo.status === 403 && saidNo.data?.error === "user_denied",
    `${saidNo.status} ${saidNo.data?.error}`,
  );
  const noTeam = await runOn(b, { ...runAsk, team: "no such team" });
  record(
    "a team B is not in by any name: B is not asked",
    noTeam.status === 403 && noTeam.data?.error === "secret_not_usable",
    `${noTeam.status} ${short(noTeam.data)}`,
  );
  const notBs = await runOn(b, { ...runAsk, secret: "prod_key" });
  record(
    "the secret for those who run the team is not B's to use: B is not even asked",
    notBs.status === 403 && notBs.data?.error === "secret_not_usable",
    `${notBs.status} ${short(notBs.data)}`,
  );
  const ran = await runOn(b, runAsk);
  record(
    "B says yes: B's Vault runs the command with the value, and hands back what it printed with the value blanked",
    ran.status === 200 &&
      ran.data?.exit_code === 4 &&
      ran.data?.stdout === `${secretValue.length} key=[secret]\n` &&
      ran.data?.stderr === "to stderr [secret]\n" &&
      !JSON.stringify(ran.data).includes(secretValue),
    `${ran.status} ${short(ran.data)}`,
  );
  const usesOnA = await until(async () => {
    const uses = (await ag(a, { do: "team-secret-uses", team })).data || [];
    return uses.length ? uses : null;
  }, 600);
  record(
    "A's Vault reads the use in the team's record: B, the secret's name and the command, never the value",
    usesOnA.ok &&
      usesOnA.got.length === 1 &&
      usesOnA.got[0].by === B.did &&
      usesOnA.got[0].name === "deploy_key" &&
      /^\/\S+ -c /.test(usesOnA.got[0].command) &&
      !JSON.stringify(usesOnA.got).includes(secretValue),
    `${usesOnA.secs} s ${short(usesOnA.got)}`,
  );
  // A yes that stands: the same command runs without asking for an hour,
  // and a changed file brings the question back.
  const standFile = `/tmp/matrix-secret-${crypto.randomBytes(6).toString("hex")}.sh`;
  fs.writeFileSync(standFile, 'echo "one ${#DEPLOY_KEY}"\n');
  const standAsk = { ...runAsk, command: ["sh", standFile] };
  const runWith = async (headers) => {
    const r = await fetch(`http://127.0.0.1:${b}/team-secret/run`, {
      method: "POST",
      headers: {
        origin: TOOL_ORIGIN,
        "content-type": "application/json",
        ...headers,
      },
      body: JSON.stringify(withToken(standAsk)),
    }).catch(() => null);
    return {
      status: r?.status ?? 0,
      data: r ? await r.json().catch(() => null) : null,
    };
  };
  const stood = await runWith({ "x-flowsta-test-stand": "1" });
  const standingOnB = (await ag(b, { do: "team-secret-standing", team })).data;
  record(
    "B says 'don't ask for an hour': the command runs, and B's Vault lists it as running without asking",
    stood.status === 200 &&
      stood.data?.stdout === "one 31\n" &&
      standingOnB?.length === 1 &&
      standingOnB[0].secret === "deploy_key" &&
      standingOnB[0].command.endsWith(` ${standFile}`),
    `${stood.status} ${short(stood.data)} ${short(standingOnB)}`,
  );
  const unasked = await runWith({ "x-flowsta-test-deny": "1" });
  record(
    "the same command again is not asked about: it runs though B would say no",
    unasked.status === 200 && unasked.data?.stdout === "one 31\n",
    `${unasked.status} ${short(unasked.data)}`,
  );
  fs.writeFileSync(standFile, 'echo "two $DEPLOY_KEY"\n');
  const changed = await runWith({ "x-flowsta-test-deny": "1" });
  record(
    "the script changed: B is asked again, says no, and nothing runs",
    changed.status === 403 && changed.data?.error === "user_denied",
    `${changed.status} ${changed.data?.error}`,
  );
  fs.writeFileSync(standFile, 'echo "one ${#DEPLOY_KEY}"\n');
  const other = await runOn(
    b,
    { ...standAsk, command: ["sh", standFile, "--force"] },
    { deny: true },
  );
  const back = await runWith({ "x-flowsta-test-deny": "1" });
  record(
    "another word on the command is another question; the script as it was runs unasked again",
    other.status === 403 &&
      other.data?.error === "user_denied" &&
      back.status === 200,
    `${other.status} ${other.data?.error}, ${back.status}`,
  );
  // Locked the way the lock button and the auto-lock do it (the network
  // stays up), then unlocked: the yes did not outlive the lock.
  const lockedB = await vaultFetch(b, "/dev/devices", {
    method: "POST",
    body: { op: "lock" },
  });
  const unlockedB = await vaultFetch(b, "/dev/unlock", {
    method: "POST",
    body: {},
  });
  const afterLock = await until(async () => {
    const tried = await runWith({ "x-flowsta-test-deny": "1" });
    return tried.status === 403 && tried.data?.error === "user_denied"
      ? tried
      : tried.status === 200
        ? { ran: true }
        : null;
  }, 120);
  record(
    "B locks the Vault and unlocks it: the same command asks again",
    lockedB.status === 200 &&
      unlockedB.status === 200 &&
      afterLock.ok &&
      !afterLock.got.ran,
    `${lockedB.status} ${unlockedB.status} ${afterLock.secs} s ${short(afterLock.got)}`,
  );
  const stoodAgain = await runWith({ "x-flowsta-test-stand": "1" });
  const standingAgain = (await ag(b, { do: "team-secret-standing", team }))
    .data;
  await ag(b, {
    do: "team-secret-standing-stop",
    id: standingAgain?.[0]?.id,
  });
  const stopped = await runWith({ "x-flowsta-test-deny": "1" });
  fs.rmSync(standFile, { force: true });
  record(
    "B stops it: the next run asks again",
    stoodAgain.status === 200 &&
      standingAgain?.length === 1 &&
      stopped.status === 403 &&
      stopped.data?.error === "user_denied",
    `${stopped.status} ${stopped.data?.error}`,
  );
  const removedSecret = await ag(a, {
    do: "team-secret-set",
    team,
    name: "deploy_key",
  });
  const goneForB = await until(async () => {
    const one = (await secretsOn(b)).find((s) => s.name === "deploy_key");
    return one && one.set === false ? one : null;
  }, 600);
  const afterGone = await runOn(b, runAsk);
  record(
    "A takes the value away: B's Vault no longer runs anything with it",
    removedSecret.ok &&
      goneForB.ok &&
      afterGone.status === 403 &&
      afterGone.data?.error === "secret_not_usable",
    `${removedSecret.why} ${goneForB.secs} s ${afterGone.status} ${short(afterGone.data)}`,
  );

  // What the flowsta tool's team commands ask of a Vault: a program on
  // this computer reads its person's teams, and asks for an invite or a
  // role change the person says yes to in one sentence.
  const toolAsk = async (
    port,
    path,
    body,
    { deny, origin = TOOL_ORIGIN } = {},
  ) => {
    const query =
      !body && origin === TOOL_ORIGIN ? `?link_token=${TOOL_TOKEN}` : "";
    const r = await fetch(`http://127.0.0.1:${port}${path}${query}`, {
      method: body ? "POST" : "GET",
      headers: {
        origin,
        ...(body ? { "content-type": "application/json" } : {}),
        ...(deny ? { "x-flowsta-test-deny": "1" } : {}),
      },
      ...(body ? { body: JSON.stringify(withToken(body, origin)) } : {}),
    }).catch(() => null);
    return {
      status: r?.status ?? 0,
      data: r ? await r.json().catch(() => null) : null,
    };
  };
  // A program asks its person to supply a secret: the Vault's own field
  // takes the value (the harness stands in for it), and the program is
  // told only that it was set.
  const supplied = `supplied-${crypto.randomBytes(12).toString("hex")}`;
  const supplyAsk = { team, secret: "deploy-key", from: "the hosting page" };
  const supplyByB = await toolAsk(b, "/team-secret/set", {
    ...supplyAsk,
    test_value: "not-b-s-to-set",
  });
  const supplyFromWeb = await toolAsk(a, "/team-secret/set", supplyAsk, {
    origin: APP_ORIGIN,
  });
  const supplyNo = await toolAsk(a, "/team-secret/set", supplyAsk, {
    deny: true,
  });
  const stillGone = (await secretsOn(a)).find((s) => s.name === "deploy_key");
  record(
    "supplying a secret: someone who may not set it is asked nothing, a web page is refused, and a no sets nothing",
    supplyByB.status === 403 &&
      supplyByB.data?.error === "secret_not_settable" &&
      supplyFromWeb.status === 403 &&
      ["not_for_web", "not_linked"].includes(supplyFromWeb.data?.error) &&
      supplyNo.status === 403 &&
      supplyNo.data?.error === "user_denied" &&
      stillGone?.set === false,
    `${supplyByB.status} ${supplyByB.data?.error} ${supplyFromWeb.status} ${supplyFromWeb.data?.error} ${supplyNo.status} ${supplyNo.data?.error} ${short(stillGone)}`,
  );
  const supplyYes = await toolAsk(a, "/team-secret/set", {
    ...supplyAsk,
    test_value: supplied,
  });
  const suppliedOnB = await until(async () => {
    const one = (await secretsOn(b)).find((s) => s.name === "deploy_key");
    return one?.set && one.here ? one : null;
  }, 600);
  const ranSupplied = suppliedOnB.ok ? await runOn(b, runAsk) : { status: 0 };
  record(
    "A supplies it for a program: the program learns only that it was set, and B's Vault runs with the new value",
    supplyYes.status === 200 &&
      supplyYes.data?.set === true &&
      !JSON.stringify(supplyYes.data).includes(supplied) &&
      suppliedOnB.ok &&
      ranSupplied.status === 200 &&
      ranSupplied.data?.stdout === `${supplied.length} key=[secret]\n` &&
      !JSON.stringify(ranSupplied.data).includes(supplied),
    `${supplyYes.status} ${short(supplyYes.data)} ${suppliedOnB.secs} s ${ranSupplied.status} ${short(ranSupplied.data)}`,
  );

  const webList = await toolAsk(b, "/team-list", null, { origin: APP_ORIGIN });
  const noList = await toolAsk(b, "/team-list", null, { deny: true });
  record(
    "a web page cannot ask for every team, and B's no to the program gives it nothing",
    webList.status === 403 &&
      webList.data?.error === "not_for_web" &&
      noList.status === 403 &&
      noList.data?.error === "user_denied",
    `${webList.status} ${webList.data?.error} ${noList.status} ${noList.data?.error}`,
  );
  const toolList = await toolAsk(b, "/team-list");
  const mineB = toolList.data?.teams?.find?.((t) => t.team === team);
  record(
    "B says yes: the program reads B's teams and roles, and nobody else in them",
    toolList.status === 200 &&
      mineB?.title === "Tool Co" &&
      Array.isArray(mineB.roles) &&
      mineB.roles.length > 0 &&
      !JSON.stringify(toolList.data).includes(A.did),
    `${toolList.status} ${short(toolList.data)}`,
  );
  const seenByA = await teamOn(a);
  const rolesOfB = seenByA?.people?.find?.((p) => p.did === B.did)?.roles || [];
  const toolChange = (what, who, role) => ({
    team: "tool co",
    what,
    who,
    role,
  });
  const unlisted = await toolAsk(
    a,
    "/team-change",
    toolChange("give_role", B.did, "no_such_role"),
  );
  const listedForA = await toolAsk(a, "/team-list");
  record(
    "a program A has not let see its teams is told nothing of them; then A lets it",
    unlisted.status === 403 &&
      unlisted.data?.error === "teams_not_listed" &&
      listedForA.status === 200,
    `${unlisted.status} ${short(unlisted.data)} ${listedForA.status}`,
  );
  const alreadyIn = await toolAsk(
    a,
    "/team-change",
    toolChange("invite", B.did, rolesOfB[0] || "member"),
  );
  const noRole = await toolAsk(
    a,
    "/team-change",
    toolChange("give_role", B.did, "no_such_role"),
  );
  const holds = await toolAsk(
    a,
    "/team-change",
    toolChange("give_role", B.did, rolesOfB[0] || "member"),
  );
  const fromPage = await toolAsk(
    a,
    "/team-change",
    toolChange("give_role", B.did, rolesOfB[0] || "member"),
    { origin: APP_ORIGIN },
  );
  record(
    "a change that cannot be made is refused before A is asked, with one answer whoever it is about; and never for a web page",
    [alreadyIn, noRole, holds].every(
      (r) => r.status === 403 && r.data?.error === "not_allowed",
    ) &&
      alreadyIn.data?.description === holds.data?.description &&
      fromPage.status === 403 &&
      fromPage.data?.error === "not_for_web",
    `${short(alreadyIn.data)} ${short(noRole.data)} ${short(holds.data)} ${fromPage.status} ${fromPage.data?.error}`,
  );
  const toGive = (seenByA?.can_give || []).find((r) => !rolesOfB.includes(r));
  if (!toGive) {
    record(
      "A has a role to give B through the program",
      false,
      short(seenByA?.can_give),
    );
    return;
  }
  const refusedGive = await toolAsk(
    a,
    "/team-change",
    toolChange("give_role", B.did, toGive),
    { deny: true },
  );
  const stillWithout = (await teamOn(a))?.people?.find?.(
    (p) => p.did === B.did,
  )?.roles;
  record(
    "A says no in the Vault: nothing changes",
    refusedGive.status === 403 &&
      refusedGive.data?.error === "user_denied" &&
      !stillWithout?.includes(toGive),
    `${refusedGive.status} ${refusedGive.data?.error} ${short(stillWithout)}`,
  );
  const roleGiven = await toolAsk(
    a,
    "/team-change",
    toolChange("give_role", B.did, toGive),
  );
  const readByB = await until(async () => {
    const t = await teamOn(b);
    return t?.people?.find?.((p) => p.did === B.did)?.roles?.includes(toGive)
      ? t
      : null;
  }, 600);
  record(
    "A says yes to one sentence: B holds the role, and B's own Vault reads it",
    roleGiven.status === 200 &&
      roleGiven.data?.done === true &&
      /^Give .+ the role /.test(roleGiven.data?.sentence || "") &&
      roleGiven.data.sentence.endsWith(" in \u201cTool Co\u201d.") &&
      readByB.ok,
    `${roleGiven.status} ${short(roleGiven.data)} ${readByB.secs} s`,
  );
  const byName = await toolAsk(
    a,
    "/team-change",
    toolChange(
      "invite",
      `nobody-${randomHash().slice(0, 16)}`,
      rolesOfB[0] || "member",
    ),
  );
  record(
    "a username nobody holds: A is not asked",
    byName.status === 404 && byName.data?.error === "no_such_person",
    `${byName.status} ${short(byName.data)}`,
  );
}

async function runAgreementLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=agreement needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  let testKey = process.env.VAULT_MATRIX_TEST_KEY || "";
  if (!testKey) {
    try {
      testKey = (await import("node:fs"))
        .readFileSync(
          `${process.env.HOME}/.config/flowsta/staging-test-key`,
          "utf8",
        )
        .trim();
    } catch {
      /* none */
    }
  }
  if (!testKey) {
    record("the staging test key is on this machine", false);
    return;
  }
  const stamp = Date.now();
  // B's address is one staging sends nothing to, so B can be invited at it.
  const emailOf = (tag) =>
    `matrix-agree-${tag}-${stamp}@${tag === "b" ? "invites.flowsta.test" : "example.com"}`;
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-agree-${randomHash().slice(0, 12)}!`,
        email: emailOf(tag),
        display_name: `Matrix Agree ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `conductor ready after ${tag.toUpperCase()}`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;

  const short = (v) => JSON.stringify(v ?? null).slice(0, 220);
  // One action of the pages. `data` is what the page would be handed.
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", {
      method: "POST",
      body,
    });
    return {
      ok: r.status === 200,
      data: r.data?.data,
      why: r.data?.description || "",
    };
  };
  const round = (port) => ag(port, { do: "round" });
  const open = async (port, key) => (await ag(port, { do: "open", key })).data;
  const rowOf = async (port, key) =>
    ((await ag(port, { do: "list" })).data || []).find(
      (row) => row.key === key,
    );
  const quota = async (port) => (await ag(port, { do: "quota" })).data;
  // A makes an agreement naming the other and sends it. Returns its key.
  const send = async (port, other, title, sign = true) => {
    const draft = await ag(port, {
      do: "new",
      template: "blank",
      title,
      other: other.did,
      text: `${title}: the two of us agree to try this out.`,
    });
    const final = await ag(port, { do: "final", key: draft.data?.key, sign });
    return {
      key: final.data?.key,
      draft: draft.data?.key,
      problems: final.data?.problems,
      why: draft.why || final.why,
    };
  };
  // Until `test` passes, both Vaults doing their minute's round in turn.
  const until = async (test, secs = 90) => {
    const t0 = Date.now();
    for (;;) {
      await round(a);
      await round(b);
      const got = await test();
      if (got)
        return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, 3000));
    }
  };
  const setUsed = async (who, used, key = testKey) => {
    const response = await fetch(`${API}/api/v1/test/signs-used`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-flowsta-test-key": key,
      },
      body: JSON.stringify({ agent_pub_key: who.agent_pub_key, used }),
    });
    return {
      status: response.status,
      body: await response.json().catch(() => null),
    };
  };

  const qa0 = await quota(a);
  const qb0 = await quota(b);
  record(
    "each starts the month with nothing used",
    qa0?.used === 0 && qb0?.used === 0 && qa0?.limit >= 2,
    `${short(qa0)} ${short(qb0)}`,
  );
  if (!(qa0?.limit >= 2)) return;
  const limit = qa0.limit;

  // 1. A stranger. B has never dealt with A: what B sends waits as a request.
  const stranger = await send(b, A, "From a stranger");
  record(
    "B makes an agreement naming A, signs it and sends it",
    !!stranger.key,
    short(stranger),
  );
  if (!stranger.key) return;
  const asked = await until(async () => rowOf(a, stranger.key));
  record(
    "it reaches A through the mailbox, as a request waiting for A",
    asked.ok &&
      asked.got?.request === true &&
      asked.got?.waiting_for_me === true,
    `${asked.secs} s ${short(asked.got && { request: asked.got.request, waiting_for_me: asked.got.waiting_for_me, state: asked.got.state })}`,
  );
  const blocked = await ag(a, { do: "block", key: stranger.key });
  const list1 = (await ag(a, { do: "blocked" })).data || [];
  record(
    "A blocks the sender: the request is gone and B is on A's list",
    blocked.ok &&
      !(await rowOf(a, stranger.key)) &&
      list1.some((x) => x.did === B.did),
    `${blocked.why} ${short(list1)}`,
  );
  // On the free plan a signature uses one of the signer's own and nothing
  // is set aside for the other party: B signs and sends a second. Both of
  // B's are then held for agreements waiting on an answer, and a third is
  // refused in those words, with "send without signing" offered.
  const second = await send(b, A, "From a blocked stranger");
  const noCoverOnFree = (await open(b, second.key))?.kept?.cover;
  record(
    "B signs and sends a second: on the free plan nothing is set aside for the other party",
    !!second.key && noCoverOnFree == null,
    `${short(second)} ${short(noCoverOnFree)}`,
  );
  const full = await send(b, A, "A third B cannot sign yet");
  record(
    "with both of B's signatures held by open agreements, a third is refused in those words",
    !full.key &&
      /held for agreements still waiting on an answer/i.test(
        JSON.stringify(full.problems),
      ) &&
      /without signing/i.test(JSON.stringify(full.problems)),
    JSON.stringify(full.problems),
  );
  // The draft B could not sign names the two agreements that hold B's
  // signatures, and the Signatures lists show B's signature on each as held.
  const heldFor = ((await open(b, full.draft))?.detail?.cost?.holding || [])
    .map((h) => h.key)
    .sort();
  record(
    "the draft B cannot sign names the two agreements holding B's signatures",
    heldFor.length === 2 &&
      heldFor.join() === [stranger.key, second.key].sort().join(),
    `${short(heldFor)} of ${short((await open(b, full.draft))?.detail?.cost)}`,
  );
  const signedB1 = (await ag(b, { do: "signatures" })).data || [];
  record(
    "B's Signatures list has its signature on each agreement, read as held",
    [stranger.key, second.key].every((key) =>
      signedB1.some(
        (r) =>
          r.kind === "agreement" &&
          r.thing_id === key &&
          r.act === "sign" &&
          r.counts === "held",
      ),
    ),
    JSON.stringify(signedB1).slice(0, 500),
  );
  const told = await until(async () => {
    const kept = (await open(b, second.key))?.kept;
    return kept?.sent?.[0]?.delivered_at ? kept : null;
  });
  record(
    'what B sends next is dropped by A, and B is told nothing (it reads "Delivered")',
    told.ok && !(await rowOf(a, second.key)),
    `${told.secs} s ${short(told.got?.sent)}`,
  );
  const unblocked = await ag(a, { do: "unblock", did: B.did });
  record(
    "A unblocks B",
    unblocked.ok && !((await ag(a, { do: "blocked" })).data || []).length,
    unblocked.why,
  );
  // B takes both back. While they were open, B's own signature on each was
  // set aside from its month's two, so B had none free for anything else.
  const heldBack = (await open(b, second.key))?.detail?.row?.state;
  const back1 = await ag(b, { do: "act", key: stranger.key, act: "withdraw" });
  const back2 = await ag(b, { do: "act", key: second.key, act: "withdraw" });
  record(
    "B withdraws the two it sent",
    back1.ok && back2.ok && back2.data?.state === "withdrawn",
    `${heldBack} ${back1.why} ${back2.why}`,
  );

  // 2. Send, "Delivered", a signature coming back.
  const main = await send(a, B, "Shared studio");
  record(
    "A makes an agreement with B, signs it and sends it",
    !!main.key && (await rowOf(a, main.key))?.state === "partly_signed",
    short(main),
  );
  if (!main.key) return;
  await round(a);
  const left = (await open(a, main.key))?.kept?.sent?.[0];
  record(
    "it is left in the mailbox, with a receipt",
    left?.to === B.did && (!!left?.receipt || !!left?.delivered_at),
    short(left),
  );
  const arrived = await until(async () => rowOf(b, main.key));
  record(
    "B collects it; from someone B has sent to before, it is not a request",
    arrived.ok &&
      arrived.got?.request === false &&
      arrived.got?.waiting_for_me === true,
    `${arrived.secs} s ${short(arrived.got && { request: arrived.got.request, waiting_for_me: arrived.got.waiting_for_me })}`,
  );
  const delivered = await until(async () => {
    const sent = (await open(a, main.key))?.kept?.sent?.[0];
    return sent?.delivered_at ? sent : null;
  });
  record(
    'A reads "Delivered" from the receipt',
    delivered.ok && delivered.got?.receipt == null,
    `${delivered.secs} s ${short(delivered.got)}`,
  );
  const costB = (await open(b, main.key))?.detail?.cost;
  record(
    "B is shown that signing uses one of its own, with both left",
    costB?.kind === "own" && costB?.left === limit,
    short(costB),
  );
  const signedB = await ag(b, { do: "act", key: main.key, act: "sign" });
  record(
    "B signs: in force on B's Vault at once",
    signedB.ok && signedB.data?.state === "in_force",
    `${signedB.why} ${signedB.data?.state}`,
  );
  const back = await until(async () => {
    const row = await rowOf(a, main.key);
    return row?.state === "in_force" ? row : null;
  });
  record(
    "B's signature comes back: in force on A's Vault",
    back.ok,
    `${back.secs} s`,
  );

  // 3. The count of signatures: each signature once, when it comes into force.
  const counted = await until(async () => {
    const [qa, qb] = [await quota(a), await quota(b)];
    return qa?.used === 1 && qb?.used === 1 ? { qa, qb } : null;
  });
  const [ka, kb] = [
    (await open(a, main.key))?.kept,
    (await open(b, main.key))?.kept,
  ];
  const ownA = ((await ag(a, { do: "signatures" })).data || []).filter(
    (r) => r.thing_id === main.key,
  );
  const ownB = ((await ag(b, { do: "signatures" })).data || []).filter(
    (r) => r.thing_id === main.key,
  );
  record(
    "each one's Signatures list reads its signature on it as one of its own, and the withdrawn ones as using none",
    ownA.some(
      (r) => r.act === "sign" && r.counts === "own" && r.state === "in_force",
    ) &&
      ownB.some((r) => r.act === "sign" && r.counts === "own") &&
      ((await ag(b, { do: "signatures" })).data || []).some(
        (r) =>
          r.thing_id === second.key && r.act === "sign" && r.counts === "none",
      ) &&
      ((await ag(b, { do: "signatures" })).data || []).some(
        (r) =>
          r.thing_id === second.key && r.act === "withdraw" && r.counts === "",
      ),
    `${JSON.stringify(ownA).slice(0, 300)} ${JSON.stringify(ownB).slice(0, 300)}`,
  );
  record(
    "each one's signature is counted once by Flowsta",
    counted.ok &&
      ka?.counted === 1 &&
      ka?.count_reported === true &&
      kb?.counted === 1 &&
      kb?.count_reported === true,
    `${counted.secs} s A ${short({ c: ka?.counted, r: ka?.count_reported })} B ${short({ c: kb?.counted, r: kb?.count_reported })} ${short(await quota(a))} ${short(await quota(b))}`,
  );
  await round(a);
  await round(b);
  await round(a);
  const again = [await quota(a), await quota(b)];
  record(
    "more rounds count nothing twice",
    again[0]?.used === 1 && again[1]?.used === 1,
    short(again),
  );

  // 4. The seal and the proof.
  const seal = await ag(a, { do: "seal", key: main.key });
  record(
    "A seals it on the public record now",
    seal.ok && seal.data?.state === "sealed",
    `${seal.why} ${short(seal.data)}`,
  );
  const proof = await ag(a, { do: "proof", key: main.key });
  const show = async () =>
    proof.data?.text
      ? ag(b, { do: "bring_in", text: proof.data.text })
      : { ok: false, why: proof.why };
  let shown = await show();
  record(
    "A's proof, handed to B's Vault, is read: every record in it holds and nothing is kept",
    shown.ok &&
      shown.data?.proof?.refused === 0 &&
      shown.data?.proof?.sealed === true &&
      shown.data?.key == null,
    `${shown.why} ${short(shown.data?.proof)}`,
  );
  // The seal is read from the public signing network by B's own Vault,
  // which has to have heard of it from A's: asked again until it has.
  const sealMinutes = Number(process.env.VAULT_MATRIX_SEAL_WAIT_MIN || 10);
  const firstLook = {
    proves: shown.data?.proof?.proves,
    looked_up: shown.data?.proof?.looked_up,
    says: (shown.data?.proof?.says || []).slice(-2),
  };
  const onRecord = (p) =>
    p?.sealed === true &&
    p?.looked_up === true &&
    p?.proves === true &&
    p?.look_again === false &&
    (p?.says || []).some((line) =>
      /was sealed on the public record on/.test(line),
    );
  // A seal a moment old that has not arrived is never called missing: the
  // first look either finds it, or holds and says it is looked for again.
  const firstProof = shown.data?.proof;
  record(
    "The first look at a seal made a moment ago finds it or says it is on its way, never that it is missing",
    onRecord(firstProof) ||
      (firstProof?.proves === true &&
        firstProof?.look_again === true &&
        !(firstProof?.says || []).some((line) => /no such seal/.test(line))),
    JSON.stringify(firstProof || null).slice(0, 700),
  );
  const t0 = Date.now();
  while (
    !onRecord(shown.data?.proof) &&
    Date.now() - t0 < sealMinutes * 60_000
  ) {
    await new Promise((r) => setTimeout(r, 15_000));
    shown = await show();
  }
  record(
    `B's Vault finds the proof's seal on the public record, and the proof proves (budget ${sealMinutes} min)`,
    onRecord(shown.data?.proof),
    `${Math.round((Date.now() - t0) / 1000)} s; first look ${short(firstLook)}; last ${JSON.stringify(shown.data?.proof || null).slice(0, 700)}`,
  );

  // The day on A's public profile: not there until A switches it on, there
  // once the public network gives the seal, gone when A switches it off.
  const profileDays = async () => {
    const answer = await fetch(
      `${API}/api/v1/profiles/by-agent-key/${encodeURIComponent(A.did)}`,
    ).catch(() => null);
    return answer?.ok ? ((await answer.json()).agreements ?? null) : null;
  };
  const daysBefore = await profileDays();
  const daysOn = await ag(a, { do: "days-set", on: true });
  const daysT0 = Date.now();
  let followed = await ag(a, { do: "days-follow" });
  while (!followed.ok && Date.now() - daysT0 < sealMinutes * 60_000) {
    await new Promise((r) => setTimeout(r, 20_000));
    followed = await ag(a, { do: "days-follow" });
  }
  const daysShown = await profileDays();
  record(
    "A's public profile shows the day A signed once A switches that on, and nothing before",
    daysBefore?.length === 0 &&
      daysOn.data?.on === true &&
      daysOn.data?.waiting === false &&
      followed.ok &&
      daysShown?.length === 1 &&
      daysShown[0].day ===
        new Date(seal.data?.at ?? 0).toISOString().slice(0, 10),
    `${Math.round((Date.now() - daysT0) / 1000)} s; before ${short(daysBefore)}; ${daysOn.why} ${short(daysOn.data)}; ${followed.why || ""}; ${short(daysShown)}`,
  );
  const daysOff = await ag(a, { do: "days-set", on: false });
  await ag(a, { do: "days-follow" });
  const daysAfter = await profileDays();
  record(
    "switched off, the day is gone from A's public profile",
    daysOff.data?.on === false &&
      daysOff.data?.waiting === false &&
      daysAfter?.length === 0,
    `${daysOff.why} ${short(daysOff.data)}; ${short(daysAfter)}`,
  );

  // 5. Decline.
  const offer = await send(a, B, "An offer B declines");
  const offered = await until(async () => rowOf(b, offer.key));
  const declined = offered.ok
    ? await ag(b, {
        do: "act",
        key: offer.key,
        act: "decline",
        note: "Not this time.",
      })
    : { ok: false, why: "never arrived" };
  const seenDeclined = await until(async () => {
    const row = await rowOf(a, offer.key);
    return row?.state === "declined" ? row : null;
  });
  record(
    "B declines an agreement and A sees it declined",
    declined.ok && declined.data?.state === "declined" && seenDeclined.ok,
    `${declined.why} ${seenDeclined.secs} s`,
  );

  // 6. Withdraw, sent without signing yet.
  const unsure = await send(a, B, "One A takes back", false);
  const gotUnsure = await until(async () => rowOf(b, unsure.key));
  record(
    "A sends one without signing yet; B has it, waiting",
    gotUnsure.ok && gotUnsure.got?.state === "waiting",
    `${short(unsure)} ${gotUnsure.got?.state}`,
  );
  const withdrawn = await ag(a, {
    do: "act",
    key: unsure.key,
    act: "withdraw",
  });
  const seenWithdrawn = await until(async () => {
    const row = await rowOf(b, unsure.key);
    return row?.state === "withdrawn" ? row : null;
  });
  record(
    "A withdraws it and B sees it withdrawn",
    withdrawn.ok && seenWithdrawn.ok,
    `${withdrawn.why} ${seenWithdrawn.secs} s`,
  );
  const sign_late = await ag(b, { do: "act", key: unsure.key, act: "sign" });
  record(
    "B cannot sign what was withdrawn",
    !sign_late.ok && /no longer open/i.test(sign_late.why),
    sign_late.why,
  );
  const stillOne = [await quota(a), await quota(b)];
  record(
    "a declined and a withdrawn agreement count nothing",
    stillOne[0]?.used === 1 && stillOne[1]?.used === 1,
    short(stillOne),
  );

  // 6b. A draft a program wrote. A linked app (the way the command-line
  // tool does it) hands A's Vault an agreement. Nothing is signed or sent
  // until A does it; the app reads only what it proposed.
  const APP = "https://matrix-app.example";
  await vaultFetch(a, "/dev/devices", {
    method: "POST",
    body: {
      op: "connect",
      client_id: "matrix_app",
      app_name: "Matrix App",
      origin: APP,
    },
  });
  const drafted = {
    format: "flowsta.agreement.v1",
    title: "Drafted by a program",
    blocks: [
      { block: "parties", roles: { client: [A.did], contractor: [B.did] } },
      {
        block: "clause",
        text: "The contractor delivers the first stage this month.",
      },
    ],
  };
  const proposed = await vaultFetch(a, "/agreements/propose", {
    method: "POST",
    origin: APP,
    body: { document: drafted },
  });
  const proposal = proposed.data?.proposal;
  const draftRow = ((await ag(a, { do: "list" })).data || []).find(
    (row) => row.title === "Drafted by a program",
  );
  record(
    "a linked app hands A's Vault a draft: it waits in A's drafts, named as the app's",
    proposed.status === 200 &&
      /^[0-9a-f]{32}$/.test(proposal || "") &&
      draftRow?.state === "draft" &&
      draftRow?.written_by_program === true &&
      draftRow?.drafted_by === "Matrix App",
    `${proposed.status} ${short(proposed.data)} ${short(draftRow && { state: draftRow.state, by: draftRow.drafted_by })}`,
  );
  const notValid = await vaultFetch(a, "/agreements/propose", {
    method: "POST",
    origin: APP,
    body: { document: { ...drafted, blocks: [] } },
  });
  const notLinked = await vaultFetch(a, "/agreements/propose", {
    method: "POST",
    origin: "https://stranger.example",
    body: { document: drafted },
  });
  record(
    "a document that is not an agreement is refused with what is wrong; an app that is not linked is refused",
    notValid.status === 400 &&
      notValid.data?.error === "not_valid" &&
      (notValid.data?.problems || []).length > 0 &&
      notLinked.status === 403,
    `${notValid.status} ${short(notValid.data)} ${notLinked.status}`,
  );
  const statusOf = async (origin = APP) =>
    vaultFetch(a, `/agreements/status?proposal=${proposal}`, { origin });
  const asDraft = await statusOf();
  const nothingAtB = !((await ag(b, { do: "list" })).data || []).some(
    (row) => row.title === "Drafted by a program",
  );
  record(
    "the app reads it as a draft, and nothing has gone to B",
    asDraft.status === 200 &&
      asDraft.data?.state === "draft" &&
      asDraft.data?.hash == null &&
      nothingAtB,
    `${asDraft.status} ${short(asDraft.data)}`,
  );
  await vaultFetch(a, "/dev/devices", {
    method: "POST",
    body: {
      op: "connect",
      client_id: "other_app",
      app_name: "Another App",
      origin: "https://other-app.example",
    },
  });
  const otherApp = await statusOf("https://other-app.example");
  record(
    "another linked app cannot read it",
    otherApp.status === 404,
    `${otherApp.status}`,
  );
  const sentDraft = draftRow
    ? await ag(a, { do: "final", key: draftRow.key, sign: false })
    : { ok: false, why: "no draft" };
  const gotDraft = await until(async () => rowOf(b, sentDraft.data?.key));
  const answered = gotDraft.ok
    ? await ag(b, { do: "act", key: sentDraft.data.key, act: "decline" })
    : { ok: false, why: "never arrived" };
  const appSees = await until(async () => {
    const now = (await statusOf()).data;
    return now?.state === "declined" ? now : null;
  });
  record(
    "A sends it; B answers; the app reads where it stands with each party's answer",
    sentDraft.ok &&
      answered.ok &&
      appSees.ok &&
      appSees.got?.hash === sentDraft.data?.key &&
      (appSees.got?.parties || []).some((p) => p.state === "declined"),
    `${sentDraft.why} ${answered.why} ${appSees.secs} s ${short(appSees.got)}`,
  );
  const exported = await vaultFetch(
    a,
    `/agreements/export?proposal=${proposal}`,
    { origin: APP },
  );
  const exportedFile = (() => {
    try {
      return JSON.parse(exported.data?.file || "null");
    } catch {
      return null;
    }
  })();
  record(
    "the app exports it as an agreement file with the signed records",
    exported.status === 200 &&
      exported.data?.draft === false &&
      (exportedFile?.signed || []).length >= 2,
    `${exported.status} ${short({ draft: exported.data?.draft, name: exported.data?.name, signed: (exportedFile?.signed || []).length })}`,
  );
  const stillOneB = [await quota(a), await quota(b)];
  record(
    "none of it used a signature",
    stillOneB[0]?.used === 1 && stillOneB[1]?.used === 1,
    short(stillOneB),
  );

  // 7. A link, for someone with no Vault: Flowsta keeps a sealed copy and
  //    the key is in the link alone.
  const link = await ag(a, { do: "link", key: main.key });
  const file = await ag(a, { do: "file", key: main.key });
  let opened = null;
  let stored = null;
  try {
    const [id, key64] = String(link.data?.url || "")
      .split("#")[1]
      .split(".");
    stored = await fetch(`${API}/auth/mail/link/${id}`).then((r) => r.json());
    const sealed = Buffer.from(stored.body, "base64");
    const { createDecipheriv } = await import("node:crypto");
    const decipher = createDecipheriv(
      "aes-256-gcm",
      Buffer.from(key64, "base64url"),
      sealed.subarray(0, 12),
    );
    decipher.setAuthTag(sealed.subarray(sealed.length - 16));
    opened = Buffer.concat([
      decipher.update(sealed.subarray(12, sealed.length - 16)),
      decipher.final(),
    ]).toString("utf8");
  } catch (e) {
    opened = `could not be opened: ${e.message}`;
  }
  record(
    "A makes a link; what Flowsta keeps opens with the link's key to the agreement and its records",
    link.ok && !!file.data?.text && opened === file.data.text,
    `${link.why} ${String(link.data?.url || "").split("#")[0]} kept ${stored?.body?.length ?? 0} chars; ${opened === file.data?.text ? "same" : String(opened).slice(0, 80)}`,
  );
  record(
    "what Flowsta keeps for the link does not hold the agreement's words",
    !!stored?.body &&
      !Buffer.from(stored.body, "base64")
        .toString("latin1")
        .includes("Shared studio"),
    "",
  );
  const sameLink = await ag(a, { do: "link", key: main.key });
  record(
    "asking again gives the same link",
    sameLink.data?.url === link.data?.url,
    "",
  );

  // 8. A saved file, handed over by hand.
  const handed = await ag(a, { do: "file", key: unsure.key });
  const taken = await ag(b, { do: "bring_in", text: handed.data?.text || "" });
  record(
    "the saved file opens in B's Vault as the agreement it is",
    /\.flowsta-agreement$/.test(handed.data?.name || "") &&
      taken.ok &&
      taken.data?.key === unsure.key &&
      taken.data?.draft === false,
    `${handed.data?.name} ${taken.why} ${short({ key: taken.data?.key, draft: taken.data?.draft })}`,
  );

  // 9. A suggested change, and an ending. Both start the month again first.
  const fresh = [await setUsed(A, 0), await setUsed(B, 0)];
  await quota(a);
  await quota(b);
  const sendAs = async (port, other, template, title) => {
    const draft = await ag(port, {
      do: "new",
      template,
      title,
      other: other.did,
      text: `${title}: one of us agrees to what the other asks, until they say otherwise.`,
    });
    const final = await ag(port, {
      do: "final",
      key: draft.data?.key,
      sign: true,
    });
    return {
      key: final.data?.key,
      problems: final.data?.problems,
      why: draft.why || final.why,
    };
  };
  const first = await sendAs(a, B, "consent", "Using the workshop");
  const gotFirst = await until(async () => rowOf(b, first.key));
  const agreed = gotFirst.ok
    ? await ag(b, { do: "act", key: first.key, act: "sign" })
    : { ok: false, why: "never arrived" };
  const inForce = await until(async () => {
    const row = await rowOf(a, first.key);
    return row?.state === "in_force" ? row : null;
  });
  record(
    "an agreement that can be ended comes into force between them",
    fresh.every((r) => r.status === 200) && agreed.ok && inForce.ok,
    `${short(first)} ${agreed.why} ${inForce.secs} s`,
  );
  // B suggests a change: a new version, B's to send. The first stands meanwhile.
  const suggestion = await ag(b, { do: "suggest", key: first.key });
  const sentNext = await ag(b, {
    do: "final",
    key: suggestion.data?.key,
    sign: true,
  });
  const next = sentNext.data?.key;
  const gotNext = await until(async () =>
    (await open(a, next))?.detail?.row?.waiting_for_me ? true : null,
  );
  const meanwhile = (await open(a, first.key))?.detail?.row;
  record(
    "B suggests a change: A has the new version to sign, and the first still stands",
    !!next &&
      next !== first.key &&
      gotNext.ok &&
      meanwhile?.state === "in_force" &&
      meanwhile?.newer === next,
    `${suggestion.why} ${sentNext.why} ${short(sentNext.data?.problems)} ${short(meanwhile && { state: meanwhile.state, newer: meanwhile.newer })}`,
  );
  const listA = ((await ag(a, { do: "list" })).data || [])
    .filter((row) => row.key === first.key || row.key === next)
    .map((row) => row.key);
  record(
    "A's list shows the two versions as one row, the newest",
    listA.length === 1 && listA[0] === next,
    short(listA),
  );
  const acceptNext = await ag(a, { do: "act", key: next, act: "sign" });
  const replaced = await until(async () => {
    const [ra, rb] = [
      (await open(a, first.key))?.detail?.row,
      (await open(b, first.key))?.detail?.row,
    ];
    return ra?.state === "replaced" &&
      rb?.state === "replaced" &&
      (await rowOf(b, next))?.state === "in_force"
      ? true
      : null;
  });
  record(
    'A signs the new version: it is in force and the first reads "replaced" on both',
    acceptNext.ok && acceptNext.data?.state === "in_force" && replaced.ok,
    `${acceptNext.why} ${acceptNext.data?.state} ${replaced.secs} s`,
  );
  const ended = await ag(a, { do: "act", key: next, act: "end" });
  const seenEnded = await until(async () => {
    const [ra, rb] = [await rowOf(a, next), await rowOf(b, next)];
    return ra?.state === "ended" && rb?.state === "ended" ? true : null;
  });
  record(
    "A ends it (no notice asked) and both read it ended",
    ended.ok && seenEnded.ok,
    `${ended.why} ${ended.data?.state} ${seenEnded.secs} s ${(await rowOf(b, next))?.state}`,
  );
  const endAgain = await ag(b, { do: "act", key: next, act: "end" });
  record(
    "what has ended cannot be ended again",
    !endAgain.ok && /in force/i.test(endAgain.why),
    endAgain.why,
  );
  const afterTwo = await until(async () => {
    const [qa, qb] = [await quota(a), await quota(b)];
    return qa?.used === 2 && qb?.used === 2 ? true : null;
  }, 60);
  record(
    "two agreements in force: two signatures counted for each, the ending none",
    afterTwo.ok,
    `${short(await quota(a))} ${short(await quota(b))}`,
  );

  // 10. The end of the month's signatures. B has none left. A is put on a
  //     paid plan: setting a signature aside for the other party is what
  //     a paid plan does.
  const setPlan = async (who, tier) => {
    const response = await fetch(`${API}/api/v1/test/plan`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-flowsta-test-key": testKey,
      },
      body: JSON.stringify({ agent_pub_key: who.agent_pub_key, tier }),
    });
    return {
      status: response.status,
      body: await response.json().catch(() => null),
    };
  };
  const wrongKey = await setUsed(B, limit, "x".repeat(40));
  const outB = await setUsed(B, limit);
  const fullA = await setUsed(A, 0);
  const paidA = await setPlan(A, "premium");
  record(
    "the staging test door sets what each has used and A's plan, and refuses a wrong key",
    wrongKey.status === 403 &&
      outB.status === 200 &&
      fullA.status === 200 &&
      paidA.status === 200,
    `${wrongKey.status} ${outB.status} ${short(outB.body)} ${fullA.status} ${paidA.status} ${short(paidA.body)}`,
  );
  const [qa1, qb1] = [await quota(a), await quota(b)];
  record(
    "each Vault hears it",
    qa1?.used === 0 &&
      qa1?.tier === "premium" &&
      qa1?.limit > limit &&
      qb1?.used === limit,
    `${short(qa1)} ${short(qb1)}`,
  );
  const coveredOne = await send(a, B, "One A covers");
  const cover = (await open(a, coveredOne.key))?.kept?.cover;
  record(
    "on a paid plan A's agreement sets aside a signature for a signer who has run out",
    !!coveredOne.key && cover?.when === "signer_is_out" && cover?.up_to === 1,
    `${short(coveredOne)} ${short(cover)}`,
  );
  const gotCovered = await until(async () => rowOf(b, coveredOne.key));
  const cost = gotCovered.ok
    ? (await open(b, coveredOne.key))?.detail?.cost
    : null;
  record(
    "B, out of signatures, is shown that A covers this one",
    cost?.kind === "covered" && cost?.marked === true,
    short(cost),
  );
  const signedCovered = await ag(b, {
    do: "act",
    key: coveredOne.key,
    act: "sign",
  });
  const mark = ((await open(b, coveredOne.key))?.kept?.signed || []).find(
    (r) => r.act === "sign" && r.signer === B.did,
  );
  record(
    "B signs with none of its own left, and the signature says it is covered",
    signedCovered.ok &&
      signedCovered.data?.state === "in_force" &&
      mark?.covered === true,
    `${signedCovered.why} ${short(mark && { covered: mark.covered })}`,
  );
  const paid = await until(async () => {
    const [qa, qb] = [await quota(a), await quota(b)];
    return qa?.used === 2 && qb?.used === limit ? { qa, qb } : null;
  });
  record(
    "both signatures count on A, none on B",
    paid.ok,
    `${paid.secs} s ${short(await quota(a))} ${short(await quota(b))}`,
  );

  // 11. A team's home. A group agreement naming both, signed by both, is a
  //     team's founding agreement: A's Vault, which made it, makes the
  //     team's private network and key, writes the agreement and its
  //     signatures into it, and hands the seed and key to B through the
  //     mailbox, signed. B's Vault takes them because A is in the team its
  //     own copy of the agreement founds, joins the home, and reads there
  //     what A wrote. (A is on the paid plan here, so B's signature is
  //     covered.)
  const group = await ag(a, {
    do: "group",
    title: "The two of us",
    other: B.did,
  });
  const founding = group.ok
    ? await ag(a, { do: "final", key: group.data?.key, sign: true })
    : { ok: false, why: group.why };
  record(
    "A makes a group agreement naming both and signs it",
    founding.ok && !!founding.data?.key,
    `${group.why} ${founding.why} ${short(founding.data)}`,
  );
  if (founding.data?.key) {
    const team = founding.data.key;
    const gotFounding = await until(async () => rowOf(b, team));
    const joined = gotFounding.ok
      ? await ag(b, { do: "act", key: team, act: "sign" })
      : { ok: false, why: "never arrived" };
    record(
      "B signs it: the team exists",
      joined.ok && joined.data?.state === "in_force",
      `${joined.why} ${joined.data?.state}`,
    );
    const teamOn = async (port) =>
      ((await ag(port, { do: "teams" })).data || []).find(
        (t) => t.team === team,
      );
    const homeA = await until(async () => {
      const t = await teamOn(a);
      return t?.home &&
        t.founding_in_home &&
        t.founding_signatures_in_home >= 3 &&
        t.handed_to?.includes(B.did)
        ? t
        : null;
    }, 240);
    record(
      "A's Vault makes the team's home, writes the agreement and its signatures into it, and leaves the key for B",
      homeA.ok &&
        homeA.got?.generation === 1 &&
        homeA.got?.members?.length === 2,
      `${homeA.secs} s ${short(homeA.got || (await teamOn(a)))}`,
    );
    const homeB = await until(async () => {
      const t = await teamOn(b);
      return t?.home && t.founding_in_home ? t : null;
    }, 600);
    record(
      "B's Vault takes the key from the mailbox, joins the home and reads there what A wrote",
      homeB.ok &&
        homeB.got?.app_id === homeA.got?.app_id &&
        homeB.got?.members?.length === 2 &&
        homeB.got?.title === "The two of us",
      `${homeB.secs} s ${short(homeB.got || (await teamOn(b)))}`,
    );
    record(
      "B, who did not make the home, hands its key to nobody",
      (homeB.got?.handed_to || []).length === 0,
      short(homeB.got?.handed_to),
    );

    // Of two people who can both remove someone, neither removes the other
    // alone: A is told so. B leaves instead, which is B's own to do, so the
    // change goes into the history at once. A's Vault then moves the home
    // to a new seed and key that B is never given: B reads nothing A writes
    // afterwards. (A removal by one person is in the joining run, in a club
    // whose rules let the committee remove a member.)
    if (homeA.ok && homeB.ok) {
      const removal = await ag(a, {
        do: "team-change",
        team,
        change: { act: "remove", member: B.did },
        note: "The run removes B",
      });
      const kept = await teamOn(a);
      record(
        "A cannot remove B alone, one of two equals: A is told why, and nothing is left waiting",
        !removal.ok &&
          /Neither removes the other alone/.test(removal.why || "") &&
          kept?.members?.length === 2 &&
          (kept?.changes || []).length === 0,
        `${removal.why} ${short(removal.data)} ${short(kept?.changes)}`,
      );
      const leaving = await ag(b, {
        do: "team-change",
        team,
        change: { act: "leave" },
        note: "The run has B leave",
      });
      record(
        "B leaves: the change is signed and placed in the team's history",
        leaving.ok &&
          leaving.data?.placed === true &&
          /^[0-9a-f]{64}$/.test(leaving.data?.proposal || ""),
        `${leaving.why} ${short(leaving.data)}`,
      );
      const movedA = await until(async () => {
        const t = await teamOn(a);
        return t?.generation === 2 && t.home && t.heads >= 1 ? t : null;
      }, 600);
      record(
        "A's Vault moves the home to a new seed and key, with the whole history in it, and says where the history stands",
        movedA.ok &&
          movedA.got?.members?.length === 1 &&
          movedA.got?.members[0] === A.did &&
          movedA.got?.number === 1 &&
          movedA.got?.made?.includes(2) &&
          movedA.got?.founding_in_home &&
          movedA.got?.in_team === true,
        `${movedA.secs} s ${short(movedA.got || (await teamOn(a)))}`,
      );
      record(
        "A hands the new key to nobody: nobody else is left in the team",
        (movedA.got?.handed_to || []).length === 0,
        short(movedA.got?.handed_to),
      );
      const outB = await until(async () => {
        const t = await teamOn(b);
        return t?.number === 1 && t.in_team === false ? t : null;
      }, 600);
      record(
        "B, in the old home, is no longer in the team",
        outB.ok &&
          outB.got?.generation === 1 &&
          outB.got?.members?.length === 1,
        `${outB.secs} s ${short(outB.got || (await teamOn(b)))}`,
      );
      record(
        "B's Vault holds what its page says of a past team: that B left, when, and what the agreement lets B keep",
        outB.got?.me === B.did &&
          outB.got?.history?.[0]?.act === "leave" &&
          outB.got.history[0].by === B.did &&
          outB.got.history[0].at > 0 &&
          outB.got?.keeping?.added === "team_keeps_and_copy",
        short(outB.got?.history),
      );
      const historyA = (await teamOn(a))?.history || [];
      record(
        "A's Vault lists it in the team's history, with who signed it and its note",
        historyA[0]?.act === "leave" &&
          historyA[0]?.by === B.did &&
          historyA[0]?.signed_by?.includes(B.did) &&
          historyA[0]?.note === "The run has B leave",
        short(historyA),
      );
      // A's note on where the history stands was written after the move.
      await until(async () => null, 60);
      const laterB = await teamOn(b);
      record(
        "B is never given the new home and reads nothing A wrote after B left",
        laterB?.generation === 1 &&
          laterB?.app_id === homeA.got?.app_id &&
          laterB?.heads === 0,
        short(laterB),
      );
      const tryB = await ag(b, {
        do: "team-change",
        team,
        change: { act: "leave" },
      });
      record(
        "B can change nothing in the team any more",
        !tryB.ok && /not in this team/i.test(String(tryB.why)),
        `${tryB.why} ${short(tryB.data)}`,
      );

      // A invites B back. The invite reaches B through the mailbox with
      // the history B needs to read the team; B's signature goes back the
      // same way; A's Vault writes it into the home and places the change;
      // then the new home's key, which B was never given, is handed over.
      // By email this time: A knows only an address. The email and its link
      // hold nothing of the team; B's Vault opens the link and answers
      // through the mailbox, and A's Vault then proposes the change that
      // adds whoever answered, which sends the invite itself.
      const uname = `inv${stamp.toString(36)}`;
      const noName = await ag(a, {
        do: "email-invite",
        team,
        email: `early-${stamp}@invites.flowsta.test`,
        roles: ["member"],
      });
      record(
        "inviting by email is refused before A has a username, and says why",
        !noName.ok && /username/i.test(noName.why),
        noName.why,
      );
      const { verifyEmail } = await import("./staging-verify-email.mjs");
      const door = await verifyEmail(A.agent_pub_key, testKey, API);
      // The link as the email would carry it, token and all: read through
      // the staging test door, since nothing is sent to these addresses.
      const emailedLink = async (email) => {
        const response = await fetch(`${API}/api/v1/test/invite-link`, {
          method: "POST",
          headers: {
            "content-type": "application/json",
            "x-flowsta-test-key": testKey,
          },
          body: JSON.stringify({ email }),
        });
        return (await response.json().catch(() => null))?.link || null;
      };
      const unameB = `inb${stamp.toString(36)}`;
      const claimed = await vaultFetch(a, "/dev/username", {
        method: "POST",
        body: { api_url: API, username: uname },
      });
      record(
        "A confirms its address and takes a username",
        door.status === 200 &&
          claimed.status === 200 &&
          claimed.data?.data === uname,
        `door ${door.status} ${claimed.status} ${claimed.data?.description || ""}`,
      );
      const address = `dana-${stamp}@invites.flowsta.test`;
      const wordy = await ag(a, {
        do: "email-invite",
        team,
        email: address,
        roles: ["member"],
        note: "See https://elsewhere.example/invite",
      });
      record(
        "a note that holds a web address is refused: the only link in the email is the invite",
        !wordy.ok && /web address/i.test(wordy.why),
        wordy.why,
      );
      const emailed = await ag(a, {
        do: "email-invite",
        team,
        email: address,
        roles: ["member"],
        note: "Come back to the two of us",
      });
      record(
        "A invites an email address to the team",
        emailed.ok && /^[A-Za-z0-9_-]{43}$/.test(emailed.data?.code || ""),
        `${emailed.why} ${short(emailed.data)}`,
      );
      const sentOn = async () =>
        ((await ag(a, { do: "email-invites" })).data || []).find(
          (i) => i.code === emailed.data?.code,
        );
      const sentRow = await sentOn();
      record(
        "A's row reads sent, with the link the email carries",
        sentRow?.state === "sent" &&
          /\/invite#[A-Za-z0-9_-]+$/.test(sentRow?.link || "") &&
          sentRow?.email === address,
        short(sentRow),
      );
      const twice = await ag(a, {
        do: "email-invite",
        team,
        email: address.toUpperCase(),
        roles: ["member"],
      });
      record(
        "the same address is not invited to the same team twice while one waits",
        !twice.ok && /already waiting/i.test(twice.why),
        twice.why,
      );
      // A second address, thought better of before its link is opened.
      const other = `ezra-${stamp}@invites.flowsta.test`;
      const second = await ag(a, { do: "email-invite", team, email: other, roles: ["member"] });
      const secondLink = await emailedLink(other);
      const onPage = async () => ((await ag(a, { do: "teams" })).data || []).find((t) => t.team === team)?.emailed || [];
      const listedBefore = await onPage();
      const takenBack = await ag(a, { do: "team-email-back", team, code: second.data?.code });
      const listedAfter = await onPage();
      record(
        "the team's page lists what was emailed and not opened, and one of them is taken back",
        second.ok &&
          [address, other].every((email) => listedBefore.some((i) => i.email === email)) &&
          takenBack.ok &&
          listedAfter.length === 1 &&
          listedAfter[0].email === address,
        `${second.why} ${takenBack.why} ${short(listedBefore)} ${short(listedAfter)}`,
      );
      const late = await ag(b, { do: "email-invite-open", link: secondLink });
      const lateB = ((await ag(b, { do: "email-invites-waiting" })).data?.waiting || []).filter((w) => w.kind === "team");
      record(
        "B opens the link that was taken back, and is told it no longer works",
        !!secondLink && late.ok && !!late.data?.closed && !late.data?.answered && lateB.length === 1 && lateB[0].closed,
        `${short(secondLink)} ${late.why} ${short(late.data)} ${short(lateB)}`,
      );
      const own = await ag(a, { do: "email-invite-open", link: sentRow?.link });
      record(
        "A cannot open its own invite",
        !own.ok && /sent yourself/i.test(own.why),
        own.why,
      );
      const teamEmailed = await emailedLink(address);
      record(
        "the email's own link carries a second part the sender's Vault never sees",
        (() => {
          const [mine, theirs] = [
            (sentRow?.link || "").split("#")[1],
            (teamEmailed || "").split("#")[1] || "",
          ];
          return (
            !!mine &&
            theirs.startsWith(`${mine}.`) &&
            theirs.length >= mine.length + 17
          );
        })(),
        `${short(teamEmailed)} against ${short(sentRow?.link)}`,
      );
      // A's Vault is locked when B opens the link. Locked, it holds nothing
      // of A's identity: only the invite's own key, the change that key
      // was certified for, and the team's history. It names B in the
      // change and sends B the invite.
      const teamInvitesB = async () =>
        (await ag(b, { do: "team-invites" })).data || [];
      const hadInvites = (await teamInvitesB()).map((i) => i.proposal);
      await round(a);
      const lockedT = await vaultFetch(a, "/dev/lock", {
        method: "POST",
        body: {},
      });
      const openedB = await ag(b, {
        do: "email-invite-open",
        link: teamEmailed || sentRow?.link,
      });
      const notYet = await vaultFetch(b, "/dev/username", {
        method: "POST",
        body: { api_url: API, username: unameB },
      });
      record(
        "a link emailed to another address confirms nothing of B's own",
        notYet.status !== 200 &&
          /verify your email/i.test(notYet.data?.description || ""),
        `${notYet.status} ${notYet.data?.description || ""}`,
      );
      record(
        "B opens the link in its Vault: its answer is left for A",
        openedB.ok &&
          openedB.data?.answered === true &&
          openedB.data?.from === A.did,
        `${openedB.why} ${short(openedB.data)}`,
      );
      const tT = Date.now();
      let early = null;
      while (Date.now() - tT < 240000 && !early) {
        await round(b);
        early =
          (await teamInvitesB()).find(
            (i) =>
              i.by === A.did &&
              i.team === team &&
              !hadInvites.includes(i.proposal),
          ) || null;
        if (!early) await new Promise((r) => setTimeout(r, 5000));
      }
      record(
        "with A's Vault locked, the invite reaches B's Vault, signed for A with the invite's own key",
        lockedT.status === 200 &&
          early?.state === "waiting" &&
          early?.roles?.join() === "member" &&
          !early?.problem,
        `lock ${lockedT.status} ${Math.round((Date.now() - tT) / 1000)} s ${short(early || (await teamInvitesB()))}`,
      );
      const unlockedT = await vaultFetch(a, "/dev/unlock", {
        method: "POST",
        body: {},
      });
      record(
        "A unlocks again, the team invite waiting",
        unlockedT.status === 200 && (await waitConductorReady(a, 180)),
        `${unlockedT.status}`,
      );
      const answered = await until(async () => {
        const r = await sentOn();
        return r?.proposal ? r : null;
      }, 300);
      record(
        "unlocked, A's Vault proposes the very change B was sent: one invite, not two",
        answered.ok && answered.got?.proposal === early?.proposal,
        `A ${short(answered.got?.proposal)} B ${short(early?.proposal)}`,
      );
      record(
        "A's Vault takes the answer: whoever opened the link is the person invited, and the change that adds them is proposed",
        answered.ok &&
          answered.got?.answered_by === B.did &&
          answered.got?.state === "opened",
        `${answered.secs} s ${short(answered.got || (await sentOn()))}`,
      );
      // An agreement by email: A's draft holds a place open for someone it
      // knows only by an address. Whoever opens the link is named in that
      // place, and with nobody else still to open theirs the agreement
      // goes out for signing. A signs with the others, having seen who.
      const draftE = await ag(a, {
        do: "new",
        template: "blank",
        title: "One by email",
        other: "",
        text: "One by email: the two of us agree to try this out.",
      });
      const noPlace = await ag(a, {
        do: "email-invite-agreement",
        key: draftE.data?.key,
        role: "first_party",
        email: emailOf("b"),
      });
      record(
        "a role with no open place takes no invite by email",
        !noPlace.ok && /no open place/i.test(noPlace.why),
        noPlace.why,
      );
      // As the pages do it: the address is noted on the draft, and emailed
      // when the maker sends. Taken back, the draft can be edited and sent again.
      const notedAg = await ag(a, {
        do: "email-note",
        key: draftE.data?.key,
        email: emailOf("b"),
      });
      const twiceAg = await ag(a, {
        do: "email-note",
        key: draftE.data?.key,
        email: emailOf("b").toUpperCase(),
      });
      record(
        "an address is noted on the draft once, and nothing is emailed yet",
        notedAg.ok &&
          !twiceAg.ok &&
          /already on this draft/i.test(twiceAg.why) &&
          ((await ag(a, { do: "email-invites" })).data || []).some(
            (i) => i.agreement === draftE.data?.key && i.state === "to_send",
          ),
        `${notedAg.why} ${twiceAg.why}`,
      );
      const firstSend = await ag(a, {
        do: "email-send",
        key: draftE.data?.key,
      });
      const firstCode = (
        (await ag(a, { do: "email-invites" })).data || []
      ).find(
        (i) => i.agreement === draftE.data?.key && i.state === "sent",
      )?.code;
      const back = await ag(a, {
        do: "email-take-back",
        key: draftE.data?.key,
      });
      const afterBack = (
        (await ag(a, { do: "email-invites" })).data || []
      ).filter((i) => i.agreement === draftE.data?.key);
      record(
        "sent, the invite can be taken back: the address stays noted and nothing waits",
        firstSend.data?.sent === 1 &&
          back.data?.taken === 1 &&
          afterBack.length === 1 &&
          afterBack[0].state === "to_send",
        `${firstSend.why} ${back.why} ${short(afterBack)}`,
      );
      const sendAg = await ag(a, { do: "email-send", key: draftE.data?.key });
      const emailedAg = {
        ok: sendAg.ok && sendAg.data?.sent === 1,
        why: sendAg.why,
        data: {
          code: ((await ag(a, { do: "email-invites" })).data || []).find(
            (i) => i.agreement === draftE.data?.key && i.state === "sent",
          )?.code,
        },
      };
      record(
        "A invites an email address to a draft agreement",
        emailedAg.ok &&
          /^[A-Za-z0-9_-]{43}$/.test(emailedAg.data?.code || "") &&
          emailedAg.data.code !== firstCode,
        `${emailedAg.why} ${short(emailedAg.data)}`,
      );
      const full = await ag(a, {
        do: "email-invite-agreement",
        key: draftE.data?.key,
        role: "second_party",
        email: `finn-${stamp}@invites.flowsta.test`,
      });
      record(
        "the one open place is not offered to a second address",
        !full.ok && /no open place/i.test(full.why),
        full.why,
      );
      const agRow = async () =>
        ((await ag(a, { do: "email-invites" })).data || []).find(
          (i) => i.code === emailedAg.data?.code,
        );
      const agLink = (await agRow())?.link;
      record(
        "its link says it is an agreement and gives its name",
        (() => {
          try {
            const v = JSON.parse(
              Buffer.from(
                (agLink || "").split("#")[1] || "",
                "base64url",
              ).toString("utf8"),
            );
            return (
              v.kind === "agreement" &&
              v.name === "One by email" &&
              v.from === A.did
            );
          } catch {
            return false;
          }
        })(),
        short(agLink),
      );
      const agEmailed = await emailedLink(emailOf("b"));
      const openedAg = await ag(b, {
        do: "email-invite-open",
        link: agEmailed || agLink,
      });
      record(
        "B opens that link in its Vault",
        openedAg.ok &&
          openedAg.data?.kind === "agreement" &&
          openedAg.data?.name === "One by email",
        `${openedAg.why} ${short(openedAg.data)}`,
      );
      const namedB = await vaultFetch(b, "/dev/username", {
        method: "POST",
        body: { api_url: API, username: unameB },
      });
      record(
        "the link emailed to B's own address confirmed it: B takes a username with no confirmation email",
        !!agEmailed && namedB.status === 200 && namedB.data?.data === unameB,
        `${namedB.status} ${namedB.data?.description || ""} ${short(agEmailed)}`,
      );
      const sentAg = await until(async () => {
        const r = await agRow();
        return r?.proposal ? r : null;
      }, 300);
      record(
        "A's Vault names whoever opened it in the open place and sends the agreement, unsigned",
        sentAg.ok &&
          sentAg.got?.answered_by === B.did &&
          sentAg.got?.state === "opened" &&
          !(await rowOf(a, draftE.data?.key)),
        `${sentAg.secs} s ${short(sentAg.got || (await agRow()))}`,
      );
      const gotAg = sentAg.ok
        ? await until(async () => rowOf(b, sentAg.got.proposal), 300)
        : { ok: false, secs: 0 };
      const madeAg = sentAg.ok ? await open(a, sentAg.got.proposal) : null;
      record(
        "the agreement reaches B's Vault naming B, with nobody's signature yet",
        gotAg.ok &&
          JSON.stringify(
            madeAg?.detail?.document?.blocks?.[0]?.roles?.second_party,
          ) === JSON.stringify([B.did]) &&
          madeAg?.kept?.records === 1,
        `${gotAg.secs} s ${short(gotAg.got)} ${short(madeAg?.detail?.document?.blocks?.[0])} records ${madeAg?.kept?.records}`,
      );
      // The same with A's Vault locked when the link is opened: a locked
      // Vault holds nothing of A's identity, only the invite's own key and
      // what that key was certified for. It names B and sends the agreement.
      const draftL = await ag(a, {
        do: "new",
        template: "blank",
        title: "One while locked",
        other: "",
        text: "One while locked: the two of us agree to try this out.",
      });
      await ag(a, {
        do: "email-note",
        key: draftL.data?.key,
        email: emailOf("b"),
      });
      const sendL = await ag(a, { do: "email-send", key: draftL.data?.key });
      await round(a);
      const lockedA = await vaultFetch(a, "/dev/lock", {
        method: "POST",
        body: {},
      });
      const linkL = await emailedLink(emailOf("b"));
      const openedL = await ag(b, { do: "email-invite-open", link: linkL });
      record(
        "A sends the invite and locks its Vault; B opens the link",
        sendL.data?.sent === 1 &&
          lockedA.status === 200 &&
          openedL.ok &&
          openedL.data?.name === "One while locked",
        `${sendL.why} lock ${lockedA.status} ${openedL.why}`,
      );
      const titled = async (port, title) =>
        ((await ag(port, { do: "list" })).data || []).filter(
          (row) => row.title === title && row.state !== "draft",
        );
      const tL = Date.now();
      let atB = [];
      while (Date.now() - tL < 240000 && atB.length === 0) {
        await round(b);
        atB = await titled(b, "One while locked");
        if (atB.length === 0) await new Promise((r) => setTimeout(r, 5000));
      }
      const kindsL = (await open(b, atB[0]?.key))?.kept?.signed || [];
      record(
        "with A's Vault still locked, the agreement reaches B naming B, made with the invite's own key",
        atB.length === 1 &&
          atB[0].parties?.some((p) => p.is_me) &&
          kindsL.length === 1 &&
          kindsL[0]?.act === "made" &&
          kindsL[0]?.signer === A.did &&
          /invite/.test(kindsL[0]?.certificate?.capabilities || "") &&
          !/sign/.test(kindsL[0]?.certificate?.capabilities || ""),
        `${Math.round((Date.now() - tL) / 1000)} s ${short(atB[0])} ${short(kindsL[0])}`,
      );
      const unlockedA = await vaultFetch(a, "/dev/unlock", {
        method: "POST",
        body: {},
      });
      record(
        "A unlocks again",
        unlockedA.status === 200 && (await waitConductorReady(a, 180)),
        `${unlockedA.status}`,
      );
      const atA = await until(async () => {
        const rows = await titled(a, "One while locked");
        return rows.length ? rows : null;
      }, 300);
      const stillOne = await until(async () => {
        const rows = await titled(b, "One while locked");
        const records = (await open(b, rows[0]?.key))?.kept?.records;
        return rows.length === 1 && records >= 2 ? { rows, records } : null;
      }, 300);
      record(
        "unlocked, A's Vault takes the same answer and holds the same agreement: B has one, now with A's own record beside the invite's",
        atA.ok &&
          stillOne.ok &&
          atA.got?.[0]?.key === stillOne.got?.rows?.[0]?.key,
        `${atA.secs} s A ${short(atA.got?.[0]?.key)} B ${short(stillOne.got || (await titled(b, "One while locked")))}`,
      );
      // "They can open it without waiting": the link carries the invite's
      // own secret and the service what it opens, sealed to that key. B's
      // Vault makes the agreement itself. A's Vault is locked and holds
      // nothing for this invite, so nothing of A's takes part.
      const addressW = `matrix-agree-w-${stamp}@invites.flowsta.test`;
      const draftW = await ag(a, {
        do: "new",
        template: "blank",
        title: "One without waiting",
        other: "",
        text: "One without waiting: the two of us agree to try this out.",
      });
      await ag(a, { do: "email-note", key: draftW.data?.key, email: addressW });
      const sendW = await ag(a, {
        do: "email-send",
        key: draftW.data?.key,
        without_waiting: true,
      });
      const rowW = ((await ag(a, { do: "email-invites" })).data || []).find(
        (i) => i.agreement === draftW.data?.key && i.state === "sent",
      );
      const lockedW = await vaultFetch(a, "/dev/lock", {
        method: "POST",
        body: {},
      });
      const forgotW = await ag(a, { do: "email-locked-forget" });
      const linkW = await emailedLink(addressW);
      const partOf = (link) => {
        try {
          return JSON.parse(
            Buffer.from(
              (link || "").split("#")[1].split(".")[0],
              "base64url",
            ).toString("utf8"),
          );
        } catch {
          return {};
        }
      };
      record(
        "A sends it to be opened without waiting: the emailed link carries the invite's secret, an ordinary one never does",
        sendW.data?.sent === 1 &&
          rowW?.without_waiting === true &&
          /^[A-Za-z0-9_-]{43}$/.test(partOf(linkW).s || "") &&
          partOf(linkL).s === undefined &&
          lockedW.status === 200 &&
          forgotW.ok,
        `${sendW.why} ${short(rowW)} s ${short(partOf(linkW).s?.length)} lock ${lockedW.status} ${forgotW.why}`,
      );
      const openedW = await ag(b, { do: "email-invite-open", link: linkW });
      const tW = Date.now();
      let atBW = [];
      while (Date.now() - tW < 120000 && atBW.length === 0) {
        await round(b);
        atBW = await titled(b, "One without waiting");
        if (atBW.length === 0) await new Promise((r) => setTimeout(r, 3000));
      }
      const kindsW = (await open(b, atBW[0]?.key))?.kept?.signed || [];
      record(
        "B opens the link: its own Vault makes the agreement naming B, with A's Vault locked and holding nothing for it",
        openedW.ok &&
          atBW.length === 1 &&
          atBW[0].parties?.some((p) => p.is_me) &&
          kindsW.length === 1 &&
          kindsW[0]?.act === "made" &&
          kindsW[0]?.signer === A.did,
        `${openedW.why} ${Math.round((Date.now() - tW) / 1000)} s ${short(atBW[0])} ${short(kindsW[0])}`,
      );
      const unlockedW = await vaultFetch(a, "/dev/unlock", {
        method: "POST",
        body: {},
      });
      record(
        "A unlocks again, the third time",
        unlockedW.status === 200 && (await waitConductorReady(a, 180)),
        `${unlockedW.status}`,
      );
      const atAW = await until(async () => {
        const rows = await titled(a, "One without waiting");
        return rows.length ? rows : null;
      }, 300);
      const oneW = await until(async () => {
        const rows = await titled(b, "One without waiting");
        const records = (await open(b, rows[0]?.key))?.kept?.records;
        return rows.length === 1 && records >= 2 ? { rows, records } : null;
      }, 300);
      record(
        "unlocked, A's Vault takes B's answer and holds the same agreement; B still has one",
        atAW.ok && oneW.ok && atAW.got?.[0]?.key === oneW.got?.rows?.[0]?.key,
        `${atAW.secs} s A ${short(atAW.got?.[0]?.key)} B ${short(oneW.got || (await titled(b, "One without waiting")))}`,
      );
      const invite = {
        ok: answered.ok,
        data: { proposal: answered.got?.proposal, placed: false },
        why: "",
      };
      record(
        "A invites B: the change waits for B's own signature",
        invite.ok &&
          (await teamOn(a))?.changes?.some(
            (c) =>
              c.proposal === invite.data.proposal &&
              c.must_sign?.includes(B.did),
          ),
        short((await teamOn(a))?.changes),
      );
      const invitesOn = async (port) =>
        ((await ag(port, { do: "team-invites" })).data || []).find(
          (i) => i.proposal === invite.data?.proposal,
        );
      const gotInvite = await until(async () => invitesOn(b), 300);
      record(
        "the invite reaches B's Vault, which reads who is in the team and who invites",
        gotInvite.ok &&
          gotInvite.got?.state === "waiting" &&
          gotInvite.got?.by === A.did &&
          gotInvite.got?.title === "The two of us" &&
          gotInvite.got?.members?.length === 1 &&
          gotInvite.got?.roles?.join() === "member" &&
          !gotInvite.got?.problem,
        `${gotInvite.secs} s ${short(gotInvite.got || (await ag(b, { do: "team-invites" })).data)}`,
      );
      record(
        "the invite carries what the team's agreement says is kept, for B to read before accepting",
        gotInvite.got?.keeping?.added === "team_keeps_and_copy" &&
          gotInvite.got?.keeping?.received === "keep" &&
          Array.isArray(gotInvite.got?.works?.tools),
        short(gotInvite.got?.keeping),
      );
      await round(a);
      await round(b);
      const newInvites = (await teamInvitesB()).filter(
        (i) => !hadInvites.includes(i.proposal),
      );
      record(
        "A's own copy of the invite, sent once unlocked, adds nothing at B: still one",
        newInvites.length === 1,
        short(newInvites.map((i) => i.proposal)),
      );
      const accepted = gotInvite.ok
        ? await ag(b, { do: "team-accept", proposal: invite.data.proposal })
        : { ok: false, why: "never arrived" };
      record(
        "B accepts: its signature is left for the team",
        accepted.ok && (await invitesOn(b))?.answer_sent_to?.includes(A.did),
        `${accepted.why} ${short(await invitesOn(b))}`,
      );
      const backA = await until(async () => {
        const t = await teamOn(a);
        return t?.number === 2 &&
          t.members?.length === 2 &&
          t.handed_to?.includes(B.did)
          ? t
          : null;
      }, 300);
      record(
        "A's Vault takes the answer, places the join in the history and hands B the new home's key",
        backA.ok &&
          backA.got?.generation === 2 &&
          backA.got?.changes?.length === 0,
        `${backA.secs} s ${short(backA.got || (await teamOn(a)))}`,
      );
      const backB = await until(async () => {
        const t = await teamOn(b);
        return t?.generation === 2 && t.in_team && t.number === 2 ? t : null;
      }, 600);
      record(
        "B takes the key from the home's maker, joins the new home and is in the team again",
        backB.ok &&
          backB.got?.members?.length === 2 &&
          backB.got?.app_id === movedA.got?.app_id,
        `${backB.secs} s ${short(backB.got || (await teamOn(b)))}`,
      );

      // A change that takes everyone: ending the group. A proposes and
      // signs; B signs in its own Vault, which completes and places it.
      if (backA.ok && backB.ok) {
        const ending = await ag(a, {
          do: "team-change",
          team,
          change: { act: "end_team" },
        });
        record(
          "A proposes to end the group: it waits for B",
          ending.ok && ending.data?.placed === false,
          `${ending.why} ${short(ending.data)}`,
        );
        const seenB = await until(async () => {
          const t = await teamOn(b);
          return (
            t?.changes?.find((c) => c.proposal === ending.data?.proposal) ||
            null
          );
        }, 600);
        record(
          "B's Vault shows the change waiting, 1 of 2 signed, B still to sign",
          seenB.ok &&
            seenB.got?.act === "end_team" &&
            seenB.got?.have === 1 &&
            seenB.got?.needed === 2 &&
            seenB.got?.could_sign?.includes(B.did),
          `${seenB.secs} s ${short(seenB.got)}`,
        );
        const signedB = seenB.ok
          ? await ag(b, {
              do: "team-sign",
              team,
              proposal: ending.data.proposal,
            })
          : { ok: false, why: "never arrived" };
        record(
          "B signs it, which completes it, and B's Vault places it in the history",
          signedB.ok && signedB.data?.placed === true,
          `${signedB.why} ${short(signedB.data)}`,
        );
        const endedA = await until(async () => {
          const t = await teamOn(a);
          return t?.ended && t.number === 3 ? t : null;
        }, 600);
        record(
          "both Vaults read that the group has ended",
          endedA.ok && (await teamOn(b))?.ended === true,
          `${endedA.secs} s ${short(endedA.got || (await teamOn(a)))}`,
        );
      }
    }
  }

  // Back on the free plan, A has used its two as well.
  const freeA = await setPlan(A, "free");
  await setUsed(A, limit);
  const qa2 = await quota(a);
  record(
    "A is back on the free plan",
    freeA.status === 200 && qa2?.tier === "free" && qa2?.limit === limit,
    `${freeA.status} ${short(qa2)}`,
  );
  const noSign = await send(a, B, "One nobody can sign");
  record(
    "A, out of signatures, is told so when it tries to sign and send",
    qa2?.used === limit &&
      !noSign.key &&
      /used this month's signatures/i.test(short(noSign.problems)),
    `${short(qa2)} ${short(noSign.problems)}`,
  );
  const noCover = await send(a, B, "One with no cover", false);
  const none = (await open(a, noCover.key))?.kept?.cover;
  record(
    "A can still send it without signing, and it carries no cover",
    !!noCover.key && none == null,
    `${short(noCover)} ${short(none)}`,
  );
  const gotNoCover = await until(async () => rowOf(b, noCover.key));
  const refused = gotNoCover.ok
    ? await ag(b, { do: "act", key: noCover.key, act: "sign" })
    : { ok: false, why: "never arrived" };
  record(
    "B, out of signatures with no cover, cannot sign and is told why",
    !refused.ok && /used this month's signatures/i.test(refused.why),
    refused.why,
  );
  const end = [await quota(a), await quota(b)];
  record(
    "a refused signature counts nothing",
    end[0]?.used === limit && end[1]?.used === limit,
    short(end),
  );
}

// ── A signature withdrawn (--phase=withdrawn) ───────────────────────────
// What anyone who checks a file is told by Flowsta's server, which reads the
// public network: signed, then withdrawn, with when and why. One FRESH
// instance (the second, when the runner started one, is left alone).
async function runWithdrawnLeg() {
  const port = Number(process.env.VAULT_MATRIX_PORT || 0);
  if (!port)
    throw new Error("--phase=withdrawn needs VAULT_MATRIX_PORT (FRESH)");
  const short = (v) => JSON.stringify(v ?? null).slice(0, 260);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const jobOn = async (path, body) => {
    const sub = await vaultFetch(port, path, {
      method: "POST",
      body: { ...body, job: true },
    });
    if (sub.status !== 200 || !sub.data?.job_id)
      return { stage: "failed", error: `${sub.status} ${short(sub.data)}` };
    let last = {};
    const deadline = Date.now() + 300_000;
    while (Date.now() < deadline) {
      last =
        (await vaultFetch(port, `/op-status/${sub.data.job_id}`)).data || {};
      if (last.stage === "done" || last.stage === "failed") break;
      await sleep(1000);
    }
    return last;
  };
  // Asked of the server until `ready`: a record takes a while to be held by the nodes.
  const told = async (hash, ready) => {
    const t0 = Date.now();
    let last = null;
    while (Date.now() - t0 < 10 * 60_000) {
      const answer = await fetch(
        `${API}/api/v1/sign-it/verify?hash=${hash}`,
      ).catch(() => null);
      if (answer?.ok) last = ((await answer.json()).signatures || [])[0];
      if (last && ready(last)) break;
      await sleep(15_000);
    }
    return { last, secs: Math.round((Date.now() - t0) / 1000) };
  };
  const made = await vaultFetch(port, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: `Matrix-withdrawn-${randomHash().slice(0, 12)}!`,
      email: `matrix-withdrawn-${Date.now()}@example.com`,
      display_name: "Matrix Withdrawn",
    },
  });
  record(
    "an identity is made on staging",
    made.status === 200 && !!made.data?.agent_pub_key,
    `${made.status} ${made.data?.error || ""}`,
  );
  if (made.status !== 200) return;
  record("its conductor is ready", await waitConductorReady(port, 180));
  record("its cells are ready", (await waitCellsReady(port, 300)) >= 0);
  const hash = randomHash();
  const signed = await jobOn("/sign-document", signBody(hash));
  record(
    "it signs a file",
    signed.stage === "done" && !!signed.result?.action_hash,
    short(signed),
  );
  if (signed.stage !== "done") return;
  const before = await told(hash, () => true);
  record(
    "the server shows the signature, not withdrawn",
    before.last?.revoked === false,
    `${before.secs} s ${short(before.last)}`,
  );
  const reason = "matrix: the wrong file";
  const gone = await jobOn("/revoke-signature", {
    action_hash: signed.result.action_hash,
    reason,
  });
  record("it withdraws the signature", gone.stage === "done", short(gone));
  const after = await told(hash, (one) => one.revoked);
  record(
    "the server says it was withdrawn, when and why",
    after.last?.revoked === true &&
      Math.abs(Date.now() - Number(after.last.revoked_at)) < 30 * 60_000 &&
      after.last.revocation_reason === reason,
    `${after.secs} s ${JSON.stringify({ revoked: after.last?.revoked, at: after.last?.revoked_at, why: after.last?.revocation_reason })}`,
  );
}

// ── A team started alone (--phase=solo) ──────────────────────────────────
// A name is all a new team takes: it exists at once, run by its maker.
// The maker invites someone from the team's page; they accept in their
// own Vault. Two FRESH instances, as for the other team legs.
// An install that ran as its identity's key, in a team nobody else holds a
// copy of, is given a key of its own: the team reads as it did before, the
// device goes on changing it, and a person invited afterward reads the same.
// Needs installs made the earlier way (VAULT_TEST_FIRST_AS_IDENTITY_KEY=1).
async function runMovedLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b || !process.env.VAULT_TEST_FIRST_AS_IDENTITY_KEY)
    throw new Error(
      "--phase=moved needs VAULT_MATRIX_PORT, VAULT_MATRIX_RESTORE_PORT (two FRESH instances) and VAULT_TEST_FIRST_AS_IDENTITY_KEY=1",
    );
  const stamp = Date.now();
  const short = (v) => JSON.stringify(v ?? null).slice(0, 300);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-moved-${randomHash().slice(0, 12)}!`,
        email: `matrix-moved-${tag}-${stamp}@example.com`,
        display_name: `Matrix Moved ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `conductor ready after ${tag.toUpperCase()}`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const dev = async (port, body) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body })).data ||
    {};
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", {
      method: "POST",
      body,
    });
    return {
      ok: r.status === 200,
      data: r.data?.data,
      why: r.data?.description || "",
    };
  };
  const until = async (test, secs = 120, every = 3000) => {
    const t0 = Date.now();
    for (;;) {
      await ag(a, { do: "round" });
      await ag(b, { do: "round" });
      const got = await test();
      if (got)
        return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await sleep(every);
    }
  };
  const st = await dev(a, { op: "status" });
  record(
    "A was made the earlier way: it runs as its identity's key",
    st.own_conductor_key === false,
    short(st),
  );
  const started = await ag(a, {
    do: "team-new",
    title: "Moved alone",
    people: [],
    template: "simple",
  });
  const team = started.data?.key;
  record(
    "A starts a team with nobody else in it",
    started.ok && /^[0-9a-f]{64}$/.test(team || ""),
    `${started.why} ${short(started.data)}`,
  );
  if (!started.ok) return;
  const teamOn = async (port) =>
    ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === team);
  const rulesOn = async (port) =>
    (await ag(port, { do: "team-rules", team })).data;
  const sentences = (rules) =>
    JSON.stringify((rules?.sentences || []).map((x) => [x.id, x.says]));
  const home = await until(
    async () => (await teamOn(a))?.members?.length === 1,
  );
  record("the team has its home on A", home.ok, `${home.secs} s`);
  const founded = await rulesOn(a);
  // Two changes A makes alone: the history is more than the founding.
  const change = async (edits, label) => {
    const before = await rulesOn(a);
    const did = await ag(a, {
      do: "team-rule-change",
      team,
      version: before?.version,
      edits,
    });
    const now = await until(async () => {
      const rules = await rulesOn(a);
      return rules?.version && rules.version !== before?.version ? rules : null;
    }, 300);
    record(label, did.ok && now.ok, `${did.why} ${now.secs} s`);
    return now.got;
  };
  await change(
    [{ rule: "needed.name", value: 1 }],
    "alone, A gives a change of name a count of its own",
  );
  const renamed = `Moved, renamed ${stamp}`;
  const before = await change(
    [{ rule: "title", value: renamed }],
    "alone, A renames the team",
  );
  const count = (await ag(a, { do: "team-home-count", team })).data?.records;
  record(
    "before the move the team reads by its new name, on a history longer than its founding",
    !!before &&
      before.version !== founded?.version &&
      (await teamOn(a))?.title === renamed &&
      count > 2,
    `${count} record(s) ${short(await teamOn(a))}`,
  );
  if (!before) return;
  // By itself (VAULT_TEST_FIRST_AS_IDENTITY_KEY=moves): nothing is asked of
  // either Vault while they are left alone, and each moves at a quiet moment.
  const itself = process.env.VAULT_TEST_FIRST_AS_IDENTITY_KEY === "moves";
  if (itself) {
    const moved = async (port) => {
      const t0 = Date.now();
      while (Date.now() - t0 < 15 * 60_000) {
        if ((await dev(port, { op: "status" })).own_conductor_key === true)
          return Math.round((Date.now() - t0) / 1000);
        await sleep(20_000);
      }
      return null;
    };
    const [ma, mb] = [await moved(a), await moved(b)];
    record(
      "left alone, both Vaults are given a key of their own without being asked",
      ma !== null && mb !== null,
      `A after ${ma} s, B after ${mb} s`,
    );
    if (ma === null || mb === null) return;
    record(
      "B's conductor and cells are ready under its new key",
      (await waitConductorReady(b, 300)) && (await waitCellsReady(b, 300)) >= 0,
    );
  } else {
    let own;
    for (let i = 0; ; i++) {
      own = await dev(a, { op: "own-key" });
      if (
        i >= 15 ||
        !/not_ready|already_running/.test(String(own.failed ?? ""))
      )
        break;
      await sleep(20_000);
    }
    record(
      "A is given a key of its own",
      typeof own.carried === "number",
      short(own),
    );
    if (typeof own.carried !== "number") return;
  }
  record(
    "conductor and cells ready under the new key",
    (await waitConductorReady(a, 300)) && (await waitCellsReady(a, 300)) >= 0,
  );
  const after = await until(async () => {
    const rules = await rulesOn(a);
    return rules?.version === before.version ? rules : null;
  }, 600);
  const countAfter = (await ag(a, { do: "team-home-count", team })).data
    ?.records;
  record(
    "under its new key, with nobody else holding the team, A reads the same version, the same sentences and every record",
    after.ok &&
      sentences(after.got) === sentences(before) &&
      (await teamOn(a))?.title === renamed &&
      countAfter >= count,
    `${after.secs} s ${countAfter} of ${count} record(s) ${short(await rulesOn(a))}`,
  );
  const stNow = await dev(a, { op: "status" });
  record(
    "A runs as a key of its own",
    stNow.own_conductor_key === true,
    short(stNow),
  );
  if (!after.ok) return;
  // The device goes on changing the team under its own key.
  const later = await change(
    [{ rule: "objection", value: { notice_days: 2, holds_days: 7 } }],
    "after the move A changes a rule, signed by the device's own key",
  );
  // Someone invited afterward reads the team as A does.
  const invite = await ag(a, {
    do: "team-change",
    team,
    change: { act: "add", member: B.did, kind: "person", roles: ["member"] },
  });
  record("A invites B", invite.ok, `${invite.why} ${short(invite.data)}`);
  const inviteOnB = async () =>
    ((await ag(b, { do: "team-invites" })).data || []).find(
      (i) => i.proposal === invite.data?.proposal,
    );
  const gotInvite = invite.ok ? await until(inviteOnB, 300) : { ok: false };
  record("the invite reaches B", gotInvite.ok, `${gotInvite.secs} s`);
  const accepted = gotInvite.ok
    ? await ag(b, { do: "team-accept", proposal: invite.data.proposal })
    : { ok: false, why: "never arrived" };
  record("B accepts", accepted.ok, accepted.why);
  const same = await until(async () => {
    const [ra, rb] = [await rulesOn(a), await rulesOn(b)];
    return (await teamOn(a))?.members?.length === 2 &&
      rb?.version &&
      rb.version === ra?.version &&
      sentences(rb) === sentences(ra)
      ? rb
      : null;
  }, 600);
  record(
    "B is in the team and reads the sentences A reads, the changes from before the move and after it",
    same.ok && !!later && sentences(same.got).includes("2 days"),
    `${same.secs} s ${short(same.got)}`,
  );
}

// Joining by a team's link: one person makes the link, another opens it
// by its code and asks, and is declined, then let in. The Vault of the
// person let in signs the invite that follows without asking again.
async function runJoinLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=join needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  const stamp = Date.now();
  const short = (v) => JSON.stringify(v ?? null).slice(0, 300);
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-join-${randomHash().slice(0, 12)}!`,
        email: `matrix-join-${tag}-${stamp}@example.com`,
        display_name: `Matrix Join ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `conductor ready after ${tag.toUpperCase()}`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", { method: "POST", body });
    return { ok: r.status === 200, data: r.data?.data, why: r.data?.description || "" };
  };
  const until = async (test, secs = 120, every = 3000) => {
    const t0 = Date.now();
    for (;;) {
      await ag(a, { do: "round" });
      await ag(b, { do: "round" });
      const got = await test();
      if (got) return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, every));
    }
  };
  // Open joining runs as a phase of its own: one identity's free
  // signatures for the month do not cover both.
  if (PHASE === "openjoin") return openJoining();
  const started = await ag(a, { do: "team-new", title: "Riverside Club", people: [], template: "simple" });
  const team = started.data?.key;
  record(
    "A starts a team alone",
    started.ok && /^[0-9a-f]{64}$/.test(team || ""),
    `${started.why} ${short(started.data)}`,
  );
  if (!team) return;
  const teamOn = async (port) =>
    ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === team);
  const homeA = await until(async () => {
    const t = await teamOn(a);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 300);
  record("the team has its home in A's Vault", homeA.ok, `${homeA.secs} s ${short(homeA.got)}`);
  if (!homeA.ok) return;
  const joining = async (port) => (await ag(port, { do: "team-joining", team })).data;
  const none = await joining(a);
  record(
    "before a link is made, A may make one, and there is none and nobody asking",
    none?.may === true && none?.link === null && none?.asks?.length === 0,
    short(none),
  );
  const made = await ag(a, { do: "team-link-make", team });
  const code = made.data?.code || "";
  record(
    "A makes the team's link: a code in four groups of five, a link that opens a Vault, about 90 days of life",
    made.ok &&
      /^[A-HJ-NP-Z2-9]{5}( [A-HJ-NP-Z2-9]{5}){3}$|^[A-HJ-NP-Z2-9]{5}(-[A-HJ-NP-Z2-9]{5}){3}$/.test(code) &&
      /^flowsta:\/\/teams\/v1\?join=[A-HJ-NP-Z2-9]{20}$/.test(made.data?.url || "") &&
      Math.abs(made.data?.ends - Date.now() - 90 * 86400000) < 3600000,
    `${made.why} ${short({ ...made.data, code: code.replace(/[A-Z0-9]/g, "x"), url: "" })}`,
  );
  if (!made.ok) return;
  const shownA = await joining(a);
  record("A's team page shows the same link", shownA?.link?.code === code, short(shownA?.asks));
  const own = await ag(a, { do: "team-join-ask", code });
  record(
    "A cannot ask by its own link, in words",
    !own.ok && /already|your own/.test(own.why),
    own.why,
  );
  const wrong = await ag(b, { do: "team-join-look", code: "AAAAA AAAAA AAAAA AAAAA" });
  record(
    "a code that is no team's opens nothing, in words",
    !wrong.ok && /no longer open/.test(wrong.why),
    wrong.why,
  );
  const notCode = await ag(b, { do: "team-join-look", code: "hello" });
  record(
    "something that is not a code is refused, in words",
    !notCode.ok && /20 letters and numbers/.test(notCode.why),
    notCode.why,
  );
  // Typed as people type: lower case, no spaces.
  const looked = await ag(b, { do: "team-join-look", code: code.replace(/[^A-Z0-9]/g, "").toLowerCase() });
  record(
    "B opens the code: the team's name, how it works in sentences, what B could do, who made the link, and nothing asked yet",
    looked.ok &&
      looked.data?.team === team &&
      looked.data?.title === "Riverside Club" &&
      looked.data?.sentences?.length > 0 &&
      looked.data?.sentences?.every((s) => s.id && s.says) &&
      looked.data?.roles?.length >= 1 &&
      looked.data?.by === A.did &&
      looked.data?.state === "open",
    `${looked.why} ${short(looked.data)}`,
  );
  const rulesA = (await ag(a, { do: "team-rules", team })).data;
  record(
    "the sentences B reads are the ones A's team page shows",
    JSON.stringify((rulesA?.sentences || []).map((s) => [s.id, s.says])) ===
      JSON.stringify((looked.data?.sentences || []).map((s) => [s.id, s.says])),
    `${short(rulesA?.sentences)} vs ${short(looked.data?.sentences)}`,
  );
  const asked = await ag(b, { do: "team-join-ask", code });
  record("B asks to join: one person is asked", asked.ok && asked.data?.left === 1, `${asked.why} ${short(asked.data)}`);
  const mine = async () => ((await ag(b, { do: "team-joins-asked" })).data || []).find((x) => x.team === team);
  const waiting = await mine();
  record(
    "B's Teams page holds the ask by the team's name, and the code now reads as asked",
    waiting?.state === "asked" &&
      waiting?.title === "Riverside Club" &&
      (await ag(b, { do: "team-join-look", code })).data?.state === "asked",
    short(waiting),
  );
  const askAt = async (did) => ((await joining(a))?.asks || []).find((x) => x.by === did);
  const seen = await until(async () => askAt(B.did), 300);
  record(
    "the ask reaches A's Vault: who asks and what they would be",
    seen.ok && seen.got?.roles?.join() === looked.data?.roles?.join(),
    `${seen.secs} s ${short(seen.got || (await joining(a)))}`,
  );
  if (!seen.ok) return;
  record(
    "no invite and no change exists yet: asking adds nobody",
    (await teamOn(a))?.members?.length === 1 && (await teamOn(a))?.changes?.length === 0,
    short(await teamOn(a)),
  );
  const no = await ag(a, { do: "team-join-decline", team, asker: B.did });
  record("A declines", no.ok && !(await askAt(B.did)), no.why);
  const told = await until(async () => {
    const x = await mine();
    return x?.state === "declined" ? x : null;
  }, 300);
  record("B is told in one line that the team did not let them in", told.ok, `${told.secs} s ${short(told.got || (await mine()))}`);
  const put = await ag(b, { do: "team-join-asked-dismiss", team });
  record("B puts the line away", put.ok && !(await mine()), put.why);
  // Asked again, and let in.
  const again = await ag(b, { do: "team-join-ask", code });
  record("B asks again", again.ok && again.data?.left === 1, `${again.why} ${short(again.data)}`);
  const seen2 = await until(async () => askAt(B.did), 300);
  record("the new ask reaches A", seen2.ok, `${seen2.secs} s ${short(await joining(a))}`);
  if (!seen2.ok) return;
  const nobody = await ag(a, { do: "team-join-let-in", team, asker: A.did });
  record("letting in someone who did not ask is refused, in words", !nobody.ok && /asking to join/.test(nobody.why), nobody.why);
  const letIn = await ag(a, { do: "team-join-let-in", team, asker: B.did });
  record(
    "A lets B in: an ordinary change that adds B, and the ask is gone from the page",
    letIn.ok && /^[0-9a-f]{64}$/.test(letIn.data?.proposal || "") && !(await askAt(B.did)),
    `${letIn.why} ${short(letIn.data)}`,
  );
  const inB = await until(async () => {
    const t = await teamOn(b);
    return t?.in_team && t.members?.length === 2 ? t : null;
  }, 600);
  record(
    "B's Vault signs the invite that follows by itself: B is in the team with nothing more to press",
    inB.ok,
    `${inB.secs} s ${short(inB.got || (await teamOn(b)) || (await ag(b, { do: "team-invites" })).data)}`,
  );
  const inA = await until(async () => {
    const t = await teamOn(a);
    return t?.members?.length === 2 && t.members.includes(B.did) ? t : null;
  }, 300);
  record("A's Vault has two members", inA.ok && inA.got?.changes?.length === 0, `${inA.secs} s ${short(inA.got || (await teamOn(a)))}`);
  record(
    "B's ask is cleared from its Teams page, and the code reads as a team B is in",
    !(await mine()) && (await ag(b, { do: "team-join-look", code })).data?.state === "member",
    short(await mine()),
  );
  const bJoining = await joining(b);
  record(
    "B, who may not let people in, is shown no link and no asks",
    bJoining?.may === false && bJoining?.link === null && bJoining?.asks?.length === 0,
    short(bJoining),
  );
  const bMake = await ag(b, { do: "team-link-make", team });
  record("B cannot make the team's link, in words", !bMake.ok && bMake.why.length > 0, bMake.why);
  // A new link takes the place of the old one; an ended link opens nothing.
  const made2 = await ag(a, { do: "team-link-make", team });
  const code2 = made2.data?.code || "";
  record("A makes a new link: a different code", made2.ok && code2 && code2 !== code, made2.why);
  const old = await ag(b, { do: "team-join-look", code });
  record("the old code no longer opens", !old.ok && /no longer open/.test(old.why), old.why);
  record("the new one does", (await ag(b, { do: "team-join-look", code: code2 })).ok, "");
  const ended = await ag(a, { do: "team-link-end", team });
  const after = await ag(b, { do: "team-join-look", code: code2 });
  record(
    "A ends the link: it no longer opens, and A's page shows none",
    ended.ok && !after.ok && /no longer open/.test(after.why) && (await joining(a))?.link === null,
    `${ended.why} ${after.why}`,
  );
  // A club: started from a name alone, a committee for a year, a link anyone can ask by.
  const club = await ag(a, { do: "team-new", title: "Hill Walkers", people: [], template: "club" });
  const clubTeam = club.data?.key;
  record("A starts a club from its name alone", club.ok && /^[0-9a-f]{64}$/.test(clubTeam || ""), `${club.why} ${short(club.data)}`);
  if (!clubTeam) return;
  const clubOn = async (port) =>
    ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === clubTeam);
  const clubHome = await until(async () => {
    const t = await clubOn(a);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 300);
  record(
    "the club exists at once: it calls itself a club and A is its committee",
    clubHome.ok && clubHome.got?.is_a === "a club" && clubHome.got?.members?.length === 1,
    `${clubHome.secs} s ${short(clubHome.got)}`,
  );
  if (!clubHome.ok) return;
  const clubRules = (await ag(a, { do: "team-rules", team: clubTeam })).data;
  const clubSays = (id) => (clubRules?.sentences || []).find((s) => s.id === id)?.says || "";
  const inAYear = new Date(Date.now() + 365 * 86400000).toISOString().slice(0, 10);
  record(
    "its sentences: the committee runs it and holds the role for a year, anyone with the link can ask to join, changes take more than half of the committee and are shown for 2 days",
    /committee run the team/.test(clubSays("run")) &&
      /It is held until the end of/.test(clubSays("role.committee")) &&
      clubRules?.answers?.["role.committee"]?.until === inAYear &&
      /Anyone who has the team's link can ask to join\. Whoever holds the role committee lets them in\./.test(clubSays("join")) &&
      /more than half/.test(clubSays("needed.change_agreement")) &&
      /for 2 days/.test(clubSays("objection")),
    short([clubSays("role.committee"), clubSays("join"), clubRules?.answers?.["role.committee"], inAYear]),
  );
  const clubLink = await ag(a, { do: "team-link-make", team: clubTeam });
  const clubLook = clubLink.ok
    ? await ag(b, { do: "team-join-look", code: clubLink.data.code })
    : { ok: false, why: clubLink.why };
  record(
    "the club's link reads to B as a club people join as members, with the sentence about joining among how it works",
    clubLook.ok &&
      clubLook.data?.title === "Hill Walkers" &&
      clubLook.data?.is_a === "a club" &&
      clubLook.data?.roles?.join() === "member" &&
      clubLook.data?.sentences?.some((s) => s.id === "join"),
    `${clubLook.why} ${short(clubLook.data)}`,
  );
  const clubAsk = clubLook.ok ? await ag(b, { do: "team-join-ask", code: clubLink.data.code }) : { ok: false };
  const clubSeen = await until(
    async () => ((await ag(a, { do: "team-joining", team: clubTeam })).data?.asks || []).find((x) => x.by === B.did),
    300,
  );
  const clubIn = clubSeen.ok ? await ag(a, { do: "team-join-let-in", team: clubTeam, asker: B.did }) : { ok: false, why: "never seen" };
  const clubB = await until(async () => {
    const t = await clubOn(b);
    return t?.in_team && t.members?.length === 2 ? t : null;
  }, 900);
  record(
    "B asks, the committee lets B in, and B is a member of the club who cannot change it or add people",
    clubAsk.ok && clubIn.ok && clubB.ok && !clubB.got?.i_may?.includes("change_agreement") && !clubB.got?.i_may?.includes("add_member"),
    `${clubIn.why} ${clubB.secs} s ${short(clubB.got || (await clubOn(b)) || (await clubOn(a))?.changes)}`,
  );
  if (!clubB.ok) return;
  // Another look: a member asks, the committee answers.
  const lookA0 = (await clubOn(a))?.look;
  record(
    "the club's agreement says when it is looked at again, and both Vaults show nobody asking: 0 of 2, it takes 1",
    /those who can change this agreement look at it again/.test(clubSays("another_look")) &&
      lookA0?.asked?.length === 0 && lookA0?.needed === 1 && lookA0?.of === 2 && lookA0?.marked === false &&
      lookA0?.i_may_answer === true &&
      clubB.got?.look?.i_may_ask === true && clubB.got?.look?.i_may_answer === false,
    short([clubSays("another_look"), lookA0, clubB.got?.look]),
  );
  const early = await ag(a, { do: "team-looked", team: clubTeam });
  record("saying it was looked at before anyone asked is refused, in words", !early.ok && early.why.length > 0, early.why);
  const askLook = await ag(b, { do: "team-look-ask", team: clubTeam });
  record("B asks for another look with one press: it counts at once", askLook.ok && askLook.data?.placed === true, `${askLook.why} ${short(askLook.data)}`);
  const twice = await ag(b, { do: "team-look-ask", team: clubTeam });
  record("B cannot ask twice, in words", !twice.ok && twice.why.length > 0, twice.why);
  const notB = await ag(b, { do: "team-looked", team: clubTeam });
  record("B, who cannot change the agreement, cannot answer, in words", !notB.ok && notB.why.length > 0, notB.why);
  const markedA = await until(async () => {
    const t = await clubOn(a);
    return t?.look?.marked && t.look.asked.includes(B.did) ? t.look : null;
  }, 600);
  record(
    "A's Vault shows B asking by name, 1 of 2, and that the committee is asked to look",
    markedA.ok && markedA.got?.asked?.length === 1 && markedA.got?.i_may_answer === true,
    `${markedA.secs} s ${short(markedA.got || (await clubOn(a))?.look)}`,
  );
  if (!markedA.ok) return;
  const answered = await ag(a, { do: "team-looked", team: clubTeam });
  record("A answers that the committee looked at it", answered.ok && answered.data?.placed === true, `${answered.why} ${short(answered.data)}`);
  const clearB = await until(async () => {
    const t = await clubOn(b);
    return t?.look && !t.look.marked && t.look.asked.length === 0 && t.look.i_may_ask ? t : null;
  }, 600);
  record(
    "on B's Vault the asks are cleared, B may ask again, and the history holds both",
    clearB.ok && ["ask_again", "looked"].every((act) => clearB.got?.history?.some((past) => past.act === act)),
    `${clearB.secs} s ${short(clearB.got?.history?.map((past) => past.act) || (await clubOn(b))?.look)}`,
  );
  // A rule changed until a day, then kept, in the first team (no change is shown first there).
  const simple = (await ag(a, { do: "team-rules", team })).data;
  const inTen = new Date(Date.now() + 10 * 86400000).toISOString().slice(0, 10);
  const timed = await ag(a, {
    do: "team-rule-change",
    team,
    version: simple?.version,
    edits: [{ rule: "needed.remove_member", value: "all", until: inTen }, { rule: "lengths.ai_days", value: 30 }],
  });
  record("A changes how many it takes to remove someone, until a day, and how long an AI is renewed for", timed.ok, `${timed.why} ${short(timed.data)}`);
  if (!timed.ok) return;
  if (timed.data?.placed === false) {
    const waits = await until(async () => (await teamOn(b))?.changes?.find((c) => c.act === "change_agreement"), 600);
    const signs = waits.ok ? await ag(b, { do: "team-sign", team, proposal: waits.got.proposal }) : { ok: false, why: "never seen" };
    record("B, who must sign a new version, signs it", signs.ok, signs.why);
  }
  const endOn = async (port) => {
    const t = await teamOn(port);
    const says = ((await ag(port, { do: "team-rules", team })).data?.sentences || []).find((s) => s.id === "ends.needed.remove_member")?.says;
    return t?.ends?.length === 1 && says ? { end: t.ends[0], says } : null;
  };
  const endA = await until(() => endOn(a), 600);
  const endB = await until(() => endOn(b), 600);
  const endDay = Date.parse(`${inTen}T00:00:00Z`) + 86400000;
  record(
    "both Vaults read the same sentence: until the end of that day, and what it goes back to",
    endA.ok && endB.ok &&
      endA.got.says === endB.got.says &&
      /^Until the end of /.test(endA.got.says) && /After that/.test(endA.got.says) &&
      endA.got.end.rule === "needed.remove_member" && endA.got.end.at === endDay && endA.got.end.says === endA.got.says,
    `${endA.secs} s ${endB.secs} s ${short([endA.got, endB.got, endDay])}`,
  );
  if (!endA.ok) return;
  const lengthOn = async (port) => {
    const rules = (await ag(port, { do: "team-rules", team })).data;
    return [rules?.answers?.["lengths.ai_days"], rules?.sentences?.find((s) => s.id === "lengths.ai_days")?.says, (await teamOn(port))?.ai_days];
  };
  const lengths = [await lengthOn(a), await lengthOn(b)];
  record(
    "both Vaults renew an AI for the 30 days the team set",
    // Only a person who may change the rules is given the answers to change.
    lengths[0][0] === 30 && lengths[1][0] === undefined &&
      lengths.every(([, says, days]) => days === 30 && says === "An AI's time in the team is renewed for 30 days at a time."),
    short(lengths),
  );
  const stale = await ag(a, { do: "team-rule-keep", team, rule: "needed.remove_member", says: "Something it never said." });
  record("keeping a sentence other than the one in force is refused, in words", !stale.ok && /changed since/.test(stale.why), stale.why);
  const kept = await ag(a, { do: "team-rule-keep", team, rule: "needed.remove_member", says: endA.got.says });
  record("A keeps the rule as it is", kept.ok, `${kept.why} ${short(kept.data)}`);
  if (kept.ok && kept.data?.placed === false) {
    const waits = await until(async () => (await teamOn(b))?.changes?.find((c) => c.act === "change_agreement"), 600);
    const signs = waits.ok ? await ag(b, { do: "team-sign", team, proposal: waits.got.proposal }) : { ok: false, why: "never seen" };
    record("B signs that too", signs.ok, signs.why);
  }
  const plain = async (port) => {
    const t = await teamOn(port);
    const rules = (await ag(port, { do: "team-rules", team })).data;
    const says = rules?.sentences?.find((s) => s.id === "needed.remove_member")?.says;
    return t?.ends?.length === 0 && says && !rules.sentences.some((s) => s.id.startsWith("ends.")) ? says : null;
  };
  const plainA = await until(() => plain(a), 600);
  const plainB = await until(() => plain(b), 600);
  record(
    "on both Vaults the day is gone and the rule stays as changed",
    plainA.ok && plainB.ok && plainA.got === plainB.got && /all/i.test(plainA.got) &&
      (await ag(a, { do: "team-rules", team })).data?.answers?.["needed.remove_member"] === "all",
    `${plainA.secs} s ${plainB.secs} s ${short([plainA.got, plainB.got])} ${short([(await teamOn(a))?.ends, (await teamOn(b))?.ends])}`,
  );
  // One person removes another: the club's committee, which is A, removes B,
  // a member with no say in it. The club's home moves to a new key B is
  // never given.
  const clubGen = (await clubOn(a))?.generation;
  const removal = await ag(a, { do: "team-change", team: clubTeam, change: { act: "remove", member: B.did }, note: "The run removes B" });
  record("A, the club's committee, removes B: it is placed in the club's history at once", removal.ok && removal.data?.placed === true, `${removal.why} ${short(removal.data)}`);
  if (!removal.ok) return;
  const clubMoved = await until(async () => {
    const t = await clubOn(a);
    return t?.members?.length === 1 && t.generation === clubGen + 1 && t.home ? t : null;
  }, 900);
  const clubPast = clubMoved.got?.history?.find((past) => past.act === "remove");
  record(
    "the club's home moves to a new key, handed to nobody, and the history says who removed B and why",
    clubMoved.ok && !(clubMoved.got.handed_to || []).includes(B.did) && clubPast?.about === B.did && clubPast?.signed_by?.includes(A.did) && clubPast?.note === "The run removes B",
    `${clubMoved.secs} s gen ${clubGen} -> ${(await clubOn(a))?.generation} ${short(clubPast)} ${short(clubMoved.got?.handed_to)}`,
  );
  const clubOut = await until(async () => {
    const t = await clubOn(b);
    return t?.in_team === false ? t : null;
  }, 900);
  const outPast = clubOut.got?.history?.find((past) => past.act === "remove");
  record(
    "B's Vault reads the removal in the old home: removed by A, when, and what B may keep",
    clubOut.ok && clubOut.got.generation === clubGen && outPast?.about === B.did && outPast?.by === A.did && outPast?.at > 0 && !!clubOut.got.keeping?.added,
    `${clubOut.secs} s ${short(outPast)} ${short(clubOut.got?.keeping)}`,
  );
  const tryClub = await ag(b, { do: "team-change", team: clubTeam, change: { act: "leave" } });
  record("B can change nothing in the club any more", !tryClub.ok && /not in this team/i.test(String(tryClub.why)), `${tryClub.why} ${short(tryClub.data)}`);
  return;
  // Open joining: a club of A's own lets anyone with its link join by themselves.
  async function openJoining() {
  const open = await ag(a, { do: "team-new", title: "Open Door", people: [], template: "club" });
  const openTeam = open.data?.key;
  record("A starts another club", open.ok && /^[0-9a-f]{64}$/.test(openTeam || ""), `${open.why} ${short(open.data)}`);
  if (!openTeam) return;
  const openOn = async (port) => ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === openTeam);
  const openHome = await until(async () => {
    const t = await openOn(a);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 300);
  const openRules = (await ag(a, { do: "team-rules", team: openTeam })).data;
  const turned = openHome.ok
    ? await ag(a, { do: "team-rule-change", team: openTeam, version: openRules?.version, edits: [{ rule: "join", value: "anyone" }, { rule: "lengths.join_link_days", value: 30 }] })
    : { ok: false, why: "no home" };
  const openSays = await until(async () => {
    const r = (await ag(a, { do: "team-rules", team: openTeam })).data;
    return r?.answers?.join === "anyone" ? r.sentences.find((s) => s.id === "join")?.says : null;
  }, 300);
  record(
    "A turns on 'Anyone with the link joins' by the team's own count, and the agreement says so",
    turned.ok && openSays.ok && /joins by themselves, with the role member/.test(openSays.got),
    `${turned.why} ${short(turned.data)} ${openSays.secs} s ${short(openSays.got)}`,
  );
  if (!openSays.ok) return;
  const openLink = await ag(a, { do: "team-link-make", team: openTeam });
  const openDays = openLink.data?.ends ? (openLink.data.ends - Date.now()) / 86400000 : null;
  record("the link works for the 30 days the team set", openDays !== null && openDays > 29.9 && openDays <= 30, `${openDays} days`);
  const openMade = await until(async () => {
    const j = (await ag(a, { do: "team-joining", team: openTeam })).data;
    const t = await openOn(a);
    return j?.anyone && j.link && (t?.history || []).some((h) => h.act === "open_link") ? j : null;
  }, 300);
  const openLook = openLink.ok ? await ag(b, { do: "team-join-look", code: openLink.data.code }) : { ok: false, why: openLink.why };
  record(
    "A makes the link: the team's history holds it, and it reads to B as one anyone joins with, as a member",
    openLink.ok && openMade.ok && openLook.ok && openLook.data?.anyone === true && openLook.data?.roles?.join() === "member",
    `${openLink.why} ${openMade.secs} s ${openLook.why} ${short(openLook.data)} ${short((await openOn(a))?.history)}`,
  );
  if (!(openLink.ok && openLook.ok)) return;
  const joinNow = await ag(b, { do: "team-join-now", code: openLink.data.code });
  const entering = ((await ag(b, { do: "team-joins-asked" })).data || []).find((x) => x.team === openTeam);
  record("B joins with one press, and B's Teams list says it is on its way", joinNow.ok && entering?.state === "entering", `${joinNow.why} ${short(entering)}`);
  const openB = await until(async () => {
    const t = await openOn(b);
    return t?.in_team && t.members?.length === 2 ? t : null;
  }, 1500);
  const bRowOnA = (await openOn(a))?.people?.find?.((p) => p.did === B.did);
  record(
    "nobody presses anything on A: B is in the club, shown on both Vaults as joined with the link, and can do nothing that is counted",
    openB.ok && bRowOnA?.by_link === true && openB.got?.people?.find?.((p) => p.did === B.did)?.by_link === true && (openB.got?.i_may || []).length === 0,
    `${openB.secs} s ${short(bRowOnA)} ${short(openB.got?.i_may)} ${short((await openOn(a))?.changes)}`,
  );
  if (!openB.ok) return;
  const openNotB = await ag(b, { do: "team-change", team: openTeam, change: { act: "add", member: A.did, kind: "person", roles: ["member"] } });
  record("B cannot propose a change, in words", !openNotB.ok && openNotB.why.length > 0, openNotB.why);
  const openEnd = await ag(a, { do: "team-link-end", team: openTeam });
  const openEnded = await until(async () => ((await openOn(a))?.history || []).some((h) => h.act === "end_link") || null, 300);
  const openAfter = await ag(b, { do: "team-join-look", code: openLink.data.code });
  record(
    "A ends the link: the team's history says so, the link no longer opens, and B is still in the club",
    openEnd.ok && openEnded.ok && !openAfter.ok && (await openOn(a))?.members?.length === 2,
    `${openEnd.why} ${openEnded.secs} s ${openAfter.why}`,
  );
  const given = await ag(a, { do: "team-change", team: openTeam, change: { act: "give_role", member: B.did, role: "committee" } });
  const openPerson = await until(async () => {
    const t = await openOn(b);
    const row = t?.people?.find?.((p) => p.did === B.did);
    return row && !row.by_link && row.roles.includes("committee") ? t : null;
  }, 900);
  record(
    "A gives B a role: from then on B is a person in the club like any other",
    given.ok && openPerson.ok && (openPerson.got?.i_may || []).includes("add_member"),
    `${given.why} ${short(given.data)} ${openPerson.secs} s ${short(openPerson.got?.i_may)}`,
  );
  if (!openPerson.ok) return;
  // Someone leaves after a joining (a change that rests on the network's
  // time) is in the history: the team's home still moves, so whoever
  // left does not keep its key.
  const genBefore = (await openOn(a))?.generation;
  const left = await ag(b, { do: "team-change", team: openTeam, change: { act: "leave" } });
  const moved = await until(async () => {
    const t = await openOn(a);
    return t?.members?.length === 1 && t.generation === genBefore + 1 && t.home ? t : null;
  }, 900);
  record(
    "B leaves: A is alone in the club again and the team's home has moved",
    left.ok && moved.ok,
    `${left.why} ${moved.secs} s gen ${genBefore} -> ${(await openOn(a))?.generation} members ${(await openOn(a))?.members?.length}`,
  );
  }
}

// A company: started from the Company template, where a change is counted
// by steps (a share of the shareholders and a number of the directors).
async function runCompanyLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=company needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  const stamp = Date.now();
  const short = (v) => JSON.stringify(v ?? null).slice(0, 400);
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-company-${randomHash().slice(0, 12)}!`,
        email: `matrix-company-${tag}-${stamp}@example.com`,
        display_name: `Matrix Company ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(`conductor ready after ${tag.toUpperCase()}`, await waitConductorReady(port, 180));
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", { method: "POST", body });
    return { ok: r.status === 200, data: r.data?.data, why: r.data?.description || "" };
  };
  const until = async (test, secs = 120, every = 3000) => {
    const t0 = Date.now();
    for (;;) {
      await ag(a, { do: "round" });
      await ag(b, { do: "round" });
      const got = await test();
      if (got) return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, every));
    }
  };
  const offered = (await ag(a, { do: "team-templates" })).data || [];
  record(
    "the Company template is offered, after the others",
    offered.map((t) => t.name).join() === "Start simple,Club,Cooperative,Company",
    short(offered.map((t) => t.name)),
  );
  const started = await ag(a, { do: "team-new", title: "Riverside Ltd", people: [], template: "company" });
  const team = started.data?.key;
  record("A starts a company from its name alone", started.ok && /^[0-9a-f]{64}$/.test(team || ""), `${started.why} ${short(started.data)}`);
  if (!team) return;
  const teamOn = async (port) => ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === team);
  const rolesOf = (t, did) => (t?.people || []).find((p) => p.did === did)?.roles || [];
  const home = await until(async () => {
    const t = await teamOn(a);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 300);
  record(
    "the company exists at once: it calls itself a company, and A is its first director and first shareholder",
    home.ok && home.got?.is_a === "a company" && home.got?.members?.length === 1 && rolesOf(home.got, A.did).join() === "director,shareholder",
    `${home.secs} s ${short(home.got)}`,
  );
  if (!home.ok) return;
  const rules = (await ag(a, { do: "team-rules", team })).data;
  const says = (id) => (rules?.sentences || []).find((x) => x.id === id)?.says || "";
  record(
    "its sentences say each step: a share of the shareholders and a number of the directors",
    /directors? run the team/.test(says("run")) &&
      says("needed.give_role") === "Giving or taking away a role takes more than half of those who hold the role shareholder and one of those who hold the role director, counted as they are that day." &&
      /two thirds of those who hold the role shareholder and more than half of those who hold the role director/.test(says("needed.change_agreement")) &&
      /three quarters of those who hold the role shareholder and all of those who hold the role director/.test(says("needed.end_team")) &&
      /for 2 days/.test(says("objection")),
    short([says("run"), says("needed.give_role"), says("needed.change_agreement"), says("needed.end_team")]),
  );
  record(
    "a rule counted by steps gives the page its steps, a rule counted by one number its number and the role a first step would be of",
    rules?.answers?.["needed.remove_member"]?.steps?.map((x) => `${x.needed} ${x.of}`).join() === "two_thirds shareholder,1 director" &&
      rules.answers["needed.add_member"] === "more_than_half" &&
      rules.step_starts?.["needed.add_member"] === "director" &&
      rules.roles?.join() === "director,shareholder,officer,staff" &&
      rules.free_roles?.join() === "officer,staff",
    short([rules?.answers, rules?.step_starts, rules?.roles]),
  );
  const pick = await ag(a, { do: "team-rule-change", team, version: rules?.version, edits: [{ rule: "needed.remove_member", value: 1 }] });
  record("picking one number for it is refused, in words", !pick.ok && /counted by steps/.test(pick.why), `${pick.why} ${short(pick.data)}`);
  // A invites B as a shareholder.
  const invite = await ag(a, { do: "team-change", team, change: { act: "add", member: B.did, kind: "person", roles: ["shareholder"] } });
  record(
    "A invites B as a shareholder: the change waits for B's own signature",
    invite.ok && (await teamOn(a))?.changes?.some((c) => c.proposal === invite.data?.proposal && c.must_sign?.includes(B.did)),
    `${invite.why} ${short((await teamOn(a))?.changes)}`,
  );
  const invitesOn = async (port) => ((await ag(port, { do: "team-invites" })).data || []).find((i) => i.proposal === invite.data?.proposal);
  const gotInvite = await until(async () => invitesOn(b), 300);
  record(
    "the invite reaches B's Vault as a shareholder of Riverside Ltd",
    gotInvite.ok && gotInvite.got?.title === "Riverside Ltd" && gotInvite.got?.roles?.join() === "shareholder" && !gotInvite.got?.problem,
    `${gotInvite.secs} s ${short(gotInvite.got)}`,
  );
  const accepted = gotInvite.ok ? await ag(b, { do: "team-accept", proposal: invite.data.proposal }) : { ok: false, why: "never arrived" };
  record("B accepts", accepted.ok, accepted.why);
  const two = async (port) => {
    const t = await teamOn(port);
    return t?.in_team && t.members?.length === 2 ? t : null;
  };
  const inA = await until(() => two(a), 300);
  const inB = await until(() => two(b), 900);
  record(
    "both Vaults hold a company of two; B is a shareholder who cannot add people or change the agreement",
    inA.ok && inB.ok && rolesOf(inB.got, B.did).join() === "shareholder" && !inB.got?.i_may?.includes("add_member") && !inB.got?.i_may?.includes("change_agreement"),
    `${inA.secs} s ${inB.secs} s ${short(inB.got || (await teamOn(b)))}`,
  );
  if (!inA.ok || !inB.ok) return;
  // A change counted by steps: B is made a director.
  const give = await ag(a, { do: "team-change", team, change: { act: "give_role", member: B.did, role: "director" } });
  record("A proposes B as a director: every step has its number, and it is shown to the team first", give.ok && give.data?.placed === false, `${give.why} ${short(give.data)}`);
  const proposal = give.data?.proposal;
  const changeOn = async (port) => (await teamOn(port))?.changes?.find((c) => c.proposal === proposal);
  const stepsOk = (c) =>
    c?.steps?.length === 2 &&
    c.steps[0].roles.join() === "shareholder" && c.steps[0].have === 1 && c.steps[0].needed === 1 && !c.steps[0].passed_over &&
    c.steps[1].roles.join() === "director" && c.steps[1].have === 1 && c.steps[1].needed === 1;
  const seen = await until(async () => {
    const [ca, cb] = [await changeOn(a), await changeOn(b)];
    return stepsOk(ca) && stepsOk(cb) ? ca : null;
  }, 600);
  record(
    "both Vaults show the change step by step: 1 of 1 shareholders (B, who it is about, is not counted) and 1 of 1 directors",
    seen.ok,
    `${seen.secs} s ${short((await changeOn(a))?.steps)} ${short((await changeOn(b))?.steps)}`,
  );
  if (!seen.ok) return;
  // B's own signature fills no step for B's seat. With everyone signed it is not held to be shown.
  const signs = await ag(b, { do: "team-sign", team, proposal });
  record("B signs it too", signs.ok, signs.why);
  const director = async (port) => {
    const t = await teamOn(port);
    return rolesOf(t, B.did).includes("director") && !t.changes?.some((c) => c.proposal === proposal) ? t : null;
  };
  const dirA = await until(() => director(a), 900);
  const dirB = await until(() => director(b), 900);
  record(
    "with everyone signed it is made: on both Vaults B is a director and a shareholder, and may now invite",
    dirA.ok && dirB.ok && rolesOf(dirB.got, B.did).join() === "director,shareholder" && dirB.got?.i_may?.includes("add_member"),
    `${dirA.secs} s ${dirB.secs} s ${short(rolesOf((await teamOn(a)), B.did))} ${short((await teamOn(b))?.changes)}`,
  );
  if (!dirA.ok || !dirB.ok) return;
  // A rule's steps are changed as steps: removing someone goes from two thirds of the shareholders to more than half.
  const before = (await ag(a, { do: "team-rules", team })).data;
  const stepped = await ag(a, {
    do: "team-rule-change",
    team,
    version: before?.version,
    edits: [{ rule: "needed.remove_member", value: { steps: [{ of: "shareholder", needed: "more_than_half" }, { of: "director", needed: 1 }] } }],
  });
  record("A changes that rule's first step: a new version of the agreement, waiting for B", stepped.ok && stepped.data?.placed !== true, `${stepped.why} ${short(stepped.data)}`);
  const version = await until(async () => {
    const c = (await teamOn(b))?.changes?.find((x) => x.act === "change_agreement");
    return c?.steps?.length === 2 ? c : null;
  }, 600);
  record(
    "B's Vault shows it step by step: 1 of 2 shareholders and 1 of 2 directors, and what it would say",
    version.ok &&
      version.got.steps.map((x) => `${x.have}/${x.needed} ${x.roles.join()}`).join() === "1/2 shareholder,1/2 director" &&
      JSON.stringify(version.got.changed || {}).includes("more than half of those who hold the role shareholder and one of those who hold the role director"),
    `${version.secs} s ${short(version.got?.steps)} ${short(version.got?.changed)}`,
  );
  const agrees = version.ok ? await ag(b, { do: "team-sign", team, proposal: version.got.proposal }) : { ok: false, why: "never seen" };
  record("B signs it", agrees.ok, agrees.why);
  const newly = async (port) => {
    const r = (await ag(port, { do: "team-rules", team })).data;
    const says = r?.sentences?.find((x) => x.id === "needed.remove_member")?.says || "";
    return /more than half of those who hold the role shareholder and one of those who hold the role director/.test(says) ? r : null;
  };
  const newA = await until(() => newly(a), 900);
  const newB = await until(() => newly(b), 900);
  record(
    "both Vaults read the rule as changed, and its steps are the new ones",
    newA.ok && newB.ok && newB.got.answers?.["needed.remove_member"]?.steps?.[0]?.needed === "more_than_half" && newA.got.version === newB.got.version && newA.got.version !== before?.version,
    `${newA.secs} s ${newB.secs} s ${short(newB.got?.answers?.["needed.remove_member"])}`,
  );
  if (!newA.ok || !newB.ok) return;
  // Its own roles and its own words for who can be a member. The role that
  // is renamed is held by both and names who started the team.
  const refused = await ag(a, { do: "team-rule-preview", team, version: newA.got.version, edits: [{ rule: "role.shareholder", value: "take_away" }] });
  record("a role that names who started the team is not taken away, said in words", !refused.ok && /started the team/.test(refused.why), refused.why);
  const own = await ag(a, {
    do: "team-rule-change",
    team,
    version: newA.got.version,
    edits: [
      { rule: "who_can_be", value: { says: "People who work at Riverside", again_every_months: 12 } },
      { rule: "roles.add", value: { name: "Night watch", may: ["read", "contribute"] } },
      { rule: "role.officer", value: "take_away" },
      { rule: "role.director", value: { name: "Trustee" } },
    ],
  });
  record("A adds a role, takes one away, renames the directors and says who can be a member, in one new version", own.ok && own.data?.placed !== true, `${own.why} ${short(own.data)}`);
  const owned = await until(async () => (await teamOn(b))?.changes?.find((x) => x.act === "change_agreement" && x.proposal !== version.got.proposal) || null, 600);
  const told = JSON.stringify(owned.got?.changed || {});
  record(
    "B's Vault says what changes: the words, the new role, the renamed one with what it was called",
    owned.ok && !owned.got.changed?.unreadable && /People who work at Riverside/.test(told) && /night watch/.test(told) && /The version before called this role director/.test(told),
    `${owned.secs} s ${short(owned.got?.changed)}`,
  );
  const agreed = owned.ok ? await ag(b, { do: "team-sign", team, proposal: owned.got.proposal }) : { ok: false, why: "never seen" };
  record("B signs that too", agreed.ok, agreed.why);
  const settled = async (port) => {
    const t = await teamOn(port);
    return t?.roles?.join() === "night_watch,shareholder,staff,trustee" && [A.did, B.did].every((did) => rolesOf(t, did).join() === "shareholder,trustee") && t.i_may?.includes("add_member") && t.who_can_be === "People who work at Riverside" ? t : null;
  };
  const ownA = await until(() => settled(a), 900);
  const ownB = await until(() => settled(b), 900);
  record(
    "both Vaults: whoever was a director is a trustee and can do what they could, the new role is there, the other is gone",
    ownA.ok && ownB.ok && !ownA.got.look_at_members,
    `${ownA.secs} s ${ownB.secs} s ${short((await teamOn(b))?.roles)} ${short(rolesOf(await teamOn(b), B.did))}`,
  );
}

// The `flowsta` tool itself, as two programs at one Vault: each is connected
// by itself and has its own teams to read; one that is paused is told so and
// the other goes on. Then a team's secret is looked for in what is about to
// be committed, and handed to a program that never shows it.
async function runToolLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const tool = process.env.FLOWSTA_TOOL;
  if (!a || !tool) throw new Error("--phase=tool needs VAULT_MATRIX_PORT (a FRESH instance) and FLOWSTA_TOOL (the flowsta program to run)");
  const [os, path] = [await import("node:os"), await import("node:path")];
  const { spawnSync } = await import("node:child_process");
  const short = (v) => JSON.stringify(v ?? null).slice(0, 400);
  const made = await vaultFetch(a, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: `Matrix-tool-${randomHash().slice(0, 12)}!`,
      email: `matrix-tool-${Date.now()}@example.com`,
      display_name: "Matrix Tool",
    },
  });
  record("A created on staging", made.status === 200 && !!made.data?.agent_pub_key, `${made.status} ${made.data?.error || ""}`);
  if (made.status !== 200) return;
  record("conductor ready after A", await waitConductorReady(a, 180));
  const ag = async (body) => {
    const r = await vaultFetch(a, "/dev/agreement", { method: "POST", body });
    return { ok: r.status === 200, data: r.data?.data, why: r.data?.description || "" };
  };
  const until = async (test, secs) => {
    const t0 = Date.now();
    for (;;) {
      await ag({ do: "round" });
      const got = await test();
      if (got || Date.now() - t0 > secs * 1000) return got;
      await new Promise((done) => setTimeout(done, 3000));
    }
  };
  const started = await ag({ do: "team-new", title: "Tool House", people: [], template: "simple" });
  const team = started.data?.key;
  const home = await until(async () => {
    const t = ((await ag({ do: "teams" })).data || []).find((one) => one.team === team);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 300);
  const value = `tool-${crypto.randomBytes(16).toString("hex")}`;
  const named = await ag({ do: "team-secret-name", team, name: "deploy_key", who: "run" });
  const set = await ag({ do: "team-secret-set", team, name: "deploy_key", value });
  record("A has a team with a secret in it", !!home && named.ok && named.data?.placed === true && set.ok, `${started.why} ${named.why} ${set.why}`);
  if (!set.ok) return;

  const work = fs.mkdtempSync(path.join(os.tmpdir(), "matrix-tool-"));
  const env = { PATH: process.env.PATH, HOME: work, FLOWSTA_CLI_HOME: path.join(work, "tool"), FLOWSTA_CLI_CLIENT_ID: SWITCHER_CLIENT_ID, GIT_CONFIG_NOSYSTEM: "1" };
  const run = (args, { cwd = work, input } = {}) => {
    const at = args.indexOf("--");
    const given = ["--vault-port", String(a)];
    const all = at < 0 ? [...args, ...given] : [...args.slice(0, at), ...given, ...args.slice(at)];
    const r = spawnSync(tool, all, { cwd, env, input, encoding: "utf8", timeout: 180_000 });
    let json = null;
    try {
      json = JSON.parse(r.stdout);
    } catch {
      // Not every answer is JSON.
    }
    return { code: r.status, out: r.stdout || "", err: r.stderr || "", json };
  };
  try {
    const status = run(["status", "--json"]);
    record("the tool finds the Vault, unlocked", status.code === 0, `${status.code} ${short(status.json)} ${status.err}`);
    const asOne = run(["--as", "Matrix Ada", "team", "list", "--json"]);
    const asTwo = run(["--as", "Matrix Bot", "team", "list", "--json"]);
    record(
      "two programs ask through the tool by their own names: each is connected and reads A's team",
      asOne.code === 0 && asTwo.code === 0 && asOne.out.includes("Tool House") && asTwo.out.includes("Tool House"),
      `${asOne.code} ${asOne.err} ${asTwo.code} ${asTwo.err} ${short(asTwo.json)}`,
    );
    const devices = async (body) => (await vaultFetch(a, "/dev/devices", { method: "POST", body })).data;
    const programs = async () => (await devices({ op: "connections" }))?.programs || [];
    const both = await programs();
    const ada = both.find((one) => one.name === "Matrix Ada");
    const bot = both.find((one) => one.name === "Matrix Bot");
    record(
      "the Vault holds them as two, each with its own key and where it runs from",
      both.length === 2 && !!ada && !!bot && ada.key !== bot.key && !!ada.runs_from && !!bot.runs_from,
      short(both),
    );
    await devices({ op: "program-pause", key: ada?.key, paused: true });
    const paused = run(["--as", "Matrix Ada", "team", "list"]);
    const other = run(["--as", "Matrix Bot", "team", "list"]);
    record("one is paused: it is told so, and the other goes on", paused.code !== 0 && /paused/i.test(paused.err + paused.out) && other.code === 0, `${paused.code} ${paused.err} ${other.code}`);
    await devices({ op: "program-pause", key: ada?.key, paused: false });
    record("let go on, it reads the team again, with the same connection", run(["--as", "Matrix Ada", "team", "list"]).code === 0 && (await programs()).length === 2);

    const repo = path.join(work, "code");
    fs.mkdirSync(repo);
    const git = (...args) => spawnSync("git", args, { cwd: repo, env, encoding: "utf8" });
    git("init", "-q");
    fs.writeFileSync(path.join(repo, "clean.js"), "export const key = process.env.DEPLOY_KEY;\n");
    git("add", "clean.js");
    const clean = run(["--as", "Matrix Ada", "secret", "check"], { cwd: repo });
    record("what is about to be committed holds no secret: the commit may go", clean.code === 0, `${clean.code} ${clean.out} ${clean.err}`);
    fs.writeFileSync(path.join(repo, "config.js"), `// development-only\nconst a = 1;\nexport const key = "${value}";\n`);
    git("add", "config.js");
    const caught = run(["--as", "Matrix Ada", "secret", "check"], { cwd: repo });
    record(
      "one is there: the check stops it, and names the file, the line, the secret and the team, never the value",
      caught.code === 1 && caught.out.includes("config.js:3") && /deploy_key/.test(caught.out) && /Tool House/.test(caught.out) && !(caught.out + caught.err).includes(value),
      `${caught.code} ${caught.out} ${caught.err}`,
    );
    fs.mkdirSync(path.join(repo, ".git", "hooks"), { recursive: true });
    fs.writeFileSync(path.join(repo, ".git", "hooks", "pre-commit"), `#!/bin/sh\n"${tool}" --as "Matrix Ada" --vault-port ${a} secret check || exit 1\n`, { mode: 0o755 });
    const commit = () => git("-c", "user.name=Matrix", "-c", "user.email=matrix@example.com", "commit", "-qm", "first");
    const stopped = commit();
    git("rm", "-q", "--cached", "config.js");
    const went = commit();
    record("as a hook it stops that commit, and lets the one without it through", stopped.status !== 0 && went.status === 0, `${stopped.status} ${went.status} ${went.stderr}`);

    const ran = run(["--as", "Matrix Bot", "run", "--team", "Tool House", "--secret", "deploy_key", "--", "/bin/sh", "-c", "echo ${#DEPLOY_KEY} $DEPLOY_KEY"]);
    record("a program runs with the secret, and what it prints comes back with the value blanked out", ran.code === 0 && ran.out.startsWith(`${value.length} `) && !(ran.out + ran.err).includes(value), `${ran.code} ${ran.out.trim()} ${ran.err}`);

    const say = (id, method, params) => JSON.stringify({ jsonrpc: "2.0", id, method, params });
    const spoke = run(["mcp"], {
      input: `${[
        say(1, "initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "Matrix AI", version: "1" } }),
        say(2, "tools/list", {}),
        say(3, "tools/call", { name: "flowsta_agreement_propose", arguments: { agreement: { format: "flowsta.agreement.v1", title: "From an AI", blocks: [{ block: "parties", roles: { client: [{ open: "The client" }], maker: [{ open: "The maker" }] } }, { block: "clause", heading: "The work", text: "The maker makes a shelf." }] } } }),
        say(4, "tools/call", { name: "flowsta_team_secret_check", arguments: { folder: repo, paths: ["config.js"] } }),
        say(5, "tools/call", { name: "flowsta_team_secret_check", arguments: { folder: repo, paths: ["clean.js"] } }),
      ].join("\n")}\n`,
    });
    const answers = spoke.out.trim().split("\n").map((line) => { try { return JSON.parse(line); } catch { return null; } });
    const answer = (id) => answers.find((one) => one?.id === id)?.result;
    const drafts = ((await ag({ do: "list" })).data || []).filter((row) => row.title === "From an AI");
    record(
      "an AI that gives its name and no other is connected under it, and what it drafts waits unsigned",
      answer(2)?.tools?.length > 0 && answer(3) && !answer(3).isError && drafts.length === 1 && (await programs()).some((one) => one.name === "Matrix AI"),
      `${short(answer(3))} ${drafts.length} ${spoke.err}`,
    );
    const said = (id) => answer(id)?.content?.[0]?.text || "";
    record(
      "the AI has code looked through before it commits: it is told the file, the line and the secret, never the value",
      answer(4)?.isError === true && /config\.js:3 .*deploy_key/.test(said(4)) && answer(5)?.isError === false && !spoke.out.includes(value),
      `${said(4)} | ${said(5)}`,
    );
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
}

// What changes later, on a team's page of blocks: a step that waits for
// people to be there, is confirmed by one Vault and followed by the other;
// one that is asked about, which those who decide then sign; and the
// agreement changed after a step came.
async function runLaterLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error("--phase=later needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)");
  const stamp = Date.now();
  const short = (v) => JSON.stringify(v ?? null).slice(0, 400);
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-later-${randomHash().slice(0, 12)}!`,
        email: `matrix-later-${tag}-${stamp}@example.com`,
        display_name: `Matrix Later ${tag.toUpperCase()}`,
      },
    });
    record(`${tag.toUpperCase()} created on staging`, made.status === 200 && !!made.data?.agent_pub_key, `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`);
    if (made.status !== 200) return null;
    record(`conductor ready after ${tag.toUpperCase()}`, await waitConductorReady(port, 180));
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", { method: "POST", body });
    return { ok: r.status === 200, data: r.data?.data, why: r.data?.description || "" };
  };
  const until = async (test, secs = 120, every = 3000) => {
    const t0 = Date.now();
    for (;;) {
      await ag(a, { do: "round" });
      await ag(b, { do: "round" });
      const got = await test();
      if (got) return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, every));
    }
  };
  const SHOP = "we open a second shop";
  const PROFIT = "we make a profit";
  const WORDS = "We share a tenth of the profit.";
  const takes = (part, needed, ...of) => ({ part, steps: [{ needed, of }] });
  const started = await ag(a, {
    do: "team-page-new",
    title: "Harbor Tools",
    is_a: "a company",
    blocks: [
      { part: "role.manager", name: "Manager", about: "Looks after the team and its apps." },
      { part: "role.staff", name: "Staff", about: "Sees what is shared and adds to it." },
      takes("add_member", 1, "manager"),
      takes("change_agreement", "all", "manager"),
      { part: "later.shop", step: { event: SHOP, by: ["manager"], needed: 1, first: { role: "staff", at_least: 1 }, blocks: [takes("add_member", 1, "manager", "staff")] } },
      { part: "later.profit", step: { event: PROFIT, by: ["manager"], needed: 1, asks: true, words: [{ heading: "Profit", text: WORDS }] } },
    ],
  });
  const team = started.data?.key;
  record("A starts a company from a page with two steps that come later", started.ok && /^[0-9a-f]{64}$/.test(team || ""), `${started.why} ${short(started.data)}`);
  if (!team) return;
  const teamOn = async (port) => ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === team);
  const pageOn = async (port) => (await ag(port, { do: "team-page", team })).data;
  const blockOf = (page, part) => (page?.blocks || []).find((one) => one.part === part);
  const saysOf = (page, part) => (blockOf(page, part)?.says || []).map((one) => one.says).join(" ");
  // Who counts for letting someone in: where it is everyone, the sentence names no role.
  const staffLetIn = (page) => (blockOf(page, "add_member")?.steps || []).some((one) => one.of?.includes("staff"));
  const stepOf = (t, id) => (t?.later || []).find((one) => one.id === id);
  // The blocks of a page as they are sent: what the Vault says of each is left out.
  const sent = (page) => page.blocks.map(({ says, short: few, then, ...block }) => block);
  const home = await until(async () => {
    const t = await teamOn(a);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 300);
  const first = await pageOn(a);
  record(
    "its page says both steps in full, and only a manager lets someone in today",
    home.ok && saysOf(first, "later.shop").includes(SHOP) && /From then on:/.test(saysOf(first, "later.shop")) && /One written part is added/.test(saysOf(first, "later.profit")) && blockOf(first, "later.profit")?.step?.words?.[0]?.text === WORDS && !staffLetIn(first),
    `${home.secs} s ${short(saysOf(first, "later.shop"))} ${short(saysOf(first, "later.profit"))}`,
  );
  if (!home.ok) return;
  record(
    "the first step waits for someone to be staff, and can't be confirmed before",
    stepOf(home.got, "shop")?.waits?.length > 0 && !stepOf(home.got, "shop").due,
    short(home.got.later),
  );
  const early = await ag(a, { do: "team-stage", team, event: "shop" });
  const stillWaits = await teamOn(a);
  record("saying it happened too early brings nothing", stepOf(stillWaits, "shop")?.state === "to_come" && !staffLetIn(await pageOn(a)), `${early.ok} ${early.why} ${short(stepOf(stillWaits, "shop"))}`);

  const invite = await ag(a, { do: "team-change", team, change: { act: "add", member: B.did, kind: "person", roles: ["staff"] } });
  const invitesOn = async (port) => ((await ag(port, { do: "team-invites" })).data || []).find((i) => i.proposal === invite.data?.proposal);
  const gotInvite = await until(async () => invitesOn(b), 300);
  record(
    "the invite shows B what changes later, before B is in",
    invite.ok && gotInvite.ok && !gotInvite.got?.problem && short(gotInvite.got).length > 0 && JSON.stringify(gotInvite.got).includes(SHOP) && JSON.stringify(gotInvite.got).includes(WORDS),
    `${invite.why} ${gotInvite.secs} s ${short(gotInvite.got)}`,
  );
  const accepted = gotInvite.ok ? await ag(b, { do: "team-accept", proposal: invite.data.proposal }) : { ok: false, why: "never arrived" };
  record("B accepts", accepted.ok, accepted.why);
  const two = async (port) => {
    const t = await teamOn(port);
    return t?.in_team && t.members?.length === 2 ? t : null;
  };
  const inA = await until(() => two(a), 300);
  const inB = await until(() => two(b), 900);
  record(
    "both Vaults hold a team of two: the first step waits for nothing but its own event, A can confirm it and B can't",
    inA.ok && inB.ok && stepOf(inA.got, "shop")?.waits?.length === 0 && stepOf(inA.got, "shop").i_can_confirm && !stepOf(inB.got, "shop")?.i_can_confirm && !inB.got.i_may?.includes("add_member"),
    `${inA.secs} s ${inB.secs} s ${short(inA.got?.later)} ${short(inB.got?.later)}`,
  );
  if (!inA.ok || !inB.ok) return;
  const notB = await ag(b, { do: "team-stage", team, event: "shop" });
  record("B, who is not a manager, can't say that it happened", !notB.ok, notB.why);
  const came = await ag(a, { do: "team-stage", team, event: "shop" });
  record("A says that it happened", came.ok, `${came.why} ${short(came.data)}`);
  const open = async (port) => {
    const [t, page] = [await teamOn(port), await pageOn(port)];
    return page && !blockOf(page, "later.shop") && blockOf(page, "later.profit") && staffLetIn(page) ? { t, page } : null;
  };
  const openA = await until(() => open(a), 600);
  const openB = await until(() => open(b), 900);
  record(
    "on both Vaults the step is in force, its block is gone from the page, the other still waits, and B may let people in",
    openA.ok && openB.ok && openB.got.t.i_may?.includes("add_member") && !openB.got.t.i_may?.includes("change_agreement") && openA.got.page.version === openB.got.page.version,
    `${openA.secs} s ${openB.secs} s ${short(openB.got?.t?.i_may || (await teamOn(b))?.later)}`,
  );
  if (!openA.ok || !openB.ok) return;

  // The agreement changed by A while a step is in force.
  const at = openA.got.page;
  const edited = [...sent(at).filter((block) => !block.step), { part: "words", heading: "Hours", text: "The shop is open on weekdays." }, ...sent(at).filter((block) => block.step)];
  const body = { team, version: at.version, title: at.title, is_a: at.is_a, blocks: edited };
  const shows = await ag(a, { do: "team-page-preview", ...body });
  record(
    "before A changes the agreement, it says the one thing that differs, and not the step that came as new",
    shows.ok && !shows.data?.missing?.length && JSON.stringify(shows.data).includes("open on weekdays") && !shows.data.parts?.includes("add_member"),
    `${shows.why} ${short(shows.data)}`,
  );
  const changed = shows.ok ? await ag(a, { do: "team-page-change", ...body, seen: shows.data.seen }) : { ok: false, why: "never shown" };
  record("A signs it, and it holds at once", changed.ok && changed.data?.placed === true, `${changed.why} ${short(changed.data)}`);
  const kept = async (port) => {
    const page = await pageOn(port);
    return page && page.version !== at.version && JSON.stringify(page.blocks).includes("open on weekdays") ? page : null;
  };
  const keptA = await until(() => kept(a), 300);
  const keptB = await until(() => kept(b), 900);
  record(
    "both Vaults read the new version: what the step brought still holds, and the next step is still to come",
    keptA.ok && keptB.ok && staffLetIn(keptB.got) && !blockOf(keptB.got, "later.shop") && !!blockOf(keptB.got, "later.profit"),
    `${keptA.secs} s ${keptB.secs} s ${short(keptB.got?.blocks?.map((one) => one.part))}`,
  );
  if (!keptA.ok || !keptB.ok) return;

  // The step that is asked about: nothing changes until it is signed.
  const made = await ag(a, { do: "team-stage", team, event: "profit" });
  record("A says that the second one happened", made.ok, `${made.why} ${short(made.data)}`);
  const due = async (port) => {
    const t = await teamOn(port);
    return stepOf(t, "profit")?.due ? t : null;
  };
  const dueA = await until(() => due(a), 600);
  const dueB = await until(() => due(b), 900);
  const waiting = await pageOn(b);
  record(
    "both Vaults say it waits for an answer, and its words are not part of the agreement yet",
    dueA.ok && dueB.ok && !waiting.blocks.some((block) => block.part === "words" && block.text?.includes("a tenth")),
    `${dueA.secs} s ${dueB.secs} s ${short(stepOf(dueB.got, "profit"))}`,
  );
  if (!dueA.ok || !dueB.ok) return;
  const now = await pageOn(a);
  const filled = { team, version: now.version, title: now.title, is_a: now.is_a, blocks: [...sent(now).filter((block) => !block.step), { part: "words", heading: "Profit", text: WORDS }] };
  const looks = await ag(a, { do: "team-page-preview", ...filled });
  record("A looks over the version with the step in it", looks.ok && !looks.data?.missing?.length && JSON.stringify(looks.data).includes(WORDS), `${looks.why} ${short(looks.data)}`);
  const answered = looks.ok ? await ag(a, { do: "team-page-change", ...filled, seen: looks.data.seen }) : { ok: false, why: "never shown" };
  record("A signs it", answered.ok && answered.data?.placed === true, `${answered.why} ${short(answered.data)}`);
  const done = async (port) => {
    const [t, page] = [await teamOn(port), await pageOn(port)];
    return page?.blocks.some((block) => block.part === "words" && block.text === WORDS) && !page.blocks.some((block) => block.step) && !stepOf(t, "profit")?.due ? page : null;
  };
  const doneA = await until(() => done(a), 300);
  const doneB = await until(() => done(b), 900);
  record(
    "both Vaults read its words as part of the agreement, with nothing left to come",
    doneA.ok && doneB.ok && doneA.got.version === doneB.got.version,
    `${doneA.secs} s ${doneB.secs} s ${short(doneB.got?.blocks?.map((one) => one.part))}`,
  );
}

async function runSoloLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=solo needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  const stamp = Date.now();
  const short = (v) => JSON.stringify(v ?? null).slice(0, 300);
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-solo-${randomHash().slice(0, 12)}!`,
        email: `matrix-solo-${tag}-${stamp}@example.com`,
        display_name: `Matrix Solo ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `conductor ready after ${tag.toUpperCase()}`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;
  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", {
      method: "POST",
      body,
    });
    return {
      ok: r.status === 200,
      data: r.data?.data,
      why: r.data?.description || "",
    };
  };
  const until = async (test, secs = 120, every = 3000) => {
    const t0 = Date.now();
    for (;;) {
      await ag(a, { do: "round" });
      await ag(b, { do: "round" });
      const got = await test();
      if (got)
        return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, every));
    }
  };
  // What the New team screen offers: the plain start first, then templates,
  // each with the sentences it fills in.
  const offered = (await ag(a, { do: "team-templates" })).data || [];
  record(
    "the templates are offered with their sentences, the plain start first, and none says owner",
    offered.length >= 2 &&
      offered[0]?.id === "simple" &&
      offered[0]?.name === "Start simple" &&
      offered.every(
        (t) =>
          t.sentences?.length >= 10 &&
          !t.sentences.some((s) => /owner/i.test(s.says)),
      ),
    short(offered.map((t) => [t.id, t.name, t.sentences?.length])),
  );
  const noName = await ag(a, {
    do: "team-new",
    title: "  ",
    people: [],
    template: "simple",
  });
  record(
    "a team with no name is refused, in words",
    !noName.ok && /Give the team a name/.test(noName.why),
    noName.why,
  );
  const started = await ag(a, {
    do: "team-new",
    title: "Started alone",
    people: [],
    template: "simple",
  });
  const team = started.data?.key;
  record(
    "A starts a team with a name and nobody else",
    started.ok && /^[0-9a-f]{64}$/.test(team || ""),
    `${started.why} ${short(started.data)}`,
  );
  if (!team) return;
  const founding = ((await ag(a, { do: "list" })).data || []).find(
    (row) => row.key === team,
  );
  record(
    "its agreement is in force on A's own signature: nobody else is waited for",
    founding?.state === "in_force" && founding?.parties?.length === 1,
    `${founding?.state} ${short(founding?.parties)}`,
  );
  const teamOn = async (port) =>
    ((await ag(port, { do: "teams" })).data || []).find((t) => t.team === team);
  const homeA = await until(async () => {
    const t = await teamOn(a);
    return t?.home && t.founding_in_home && t.in_team ? t : null;
  }, 300);
  record(
    "the team exists at once in A's Vault: a home, A in it, one member, and A may invite and change the agreement",
    homeA.ok &&
      homeA.got?.members?.length === 1 &&
      homeA.got?.members?.[0] === A.did &&
      homeA.got?.i_may?.includes("add_member") &&
      homeA.got?.i_may?.includes("change_agreement"),
    `${homeA.secs} s ${short(homeA.got || (await teamOn(a)))}`,
  );
  if (!homeA.ok) return;
  // A invites B from the team's page.
  const invite = await ag(a, {
    do: "team-change",
    team,
    change: { act: "add", member: B.did, kind: "person", roles: ["member"] },
  });
  record(
    "A invites B: the change waits for B's own signature",
    invite.ok &&
      (await teamOn(a))?.changes?.some(
        (c) =>
          c.proposal === invite.data?.proposal && c.must_sign?.includes(B.did),
      ),
    `${invite.why} ${short((await teamOn(a))?.changes)}`,
  );
  const invitesOn = async (port) =>
    ((await ag(port, { do: "team-invites" })).data || []).find(
      (i) => i.proposal === invite.data?.proposal,
    );
  const gotInvite = await until(async () => invitesOn(b), 300);
  record(
    "the invite reaches B's Vault, which reads the team's name, who invites and who is in it",
    gotInvite.ok &&
      gotInvite.got?.state === "waiting" &&
      gotInvite.got?.by === A.did &&
      gotInvite.got?.title === "Started alone" &&
      gotInvite.got?.members?.length === 1 &&
      gotInvite.got?.roles?.join() === "member" &&
      !gotInvite.got?.problem,
    `${gotInvite.secs} s ${short(gotInvite.got || (await ag(b, { do: "team-invites" })).data)}`,
  );
  const accepted = gotInvite.ok
    ? await ag(b, { do: "team-accept", proposal: invite.data.proposal })
    : { ok: false, why: "never arrived" };
  record("B accepts", accepted.ok, accepted.why);
  const backA = await until(async () => {
    const t = await teamOn(a);
    return t?.members?.length === 2 && t.handed_to?.includes(B.did) ? t : null;
  }, 300);
  record(
    "A's Vault takes the answer: two members, and B is handed the home's key",
    backA.ok && backA.got?.changes?.length === 0,
    `${backA.secs} s ${short(backA.got || (await teamOn(a)))}`,
  );
  const backB = await until(async () => {
    const t = await teamOn(b);
    return t?.in_team && t.members?.length === 2 ? t : null;
  }, 600);
  record(
    "B is in the team, as a member who cannot change its agreement",
    backB.ok && !backB.got?.i_may?.includes("change_agreement"),
    `${backB.secs} s ${short(backB.got || (await teamOn(b)))}`,
  );
  // How the team works is read as sentences made from its rules.
  const rulesA = (await ag(a, { do: "team-rules", team })).data;
  const says = (rules, id) =>
    (rules?.sentences || []).find((s) => s.id === id)?.says || "";
  record(
    "A reads how the team works in sentences, may change them, and nobody takes over yet",
    rulesA?.i_may_change === true &&
      rulesA?.ask_who_takes_over === true &&
      rulesA?.answers?.cannot_act === "nobody_yet" &&
      rulesA?.answers?.["needed.add_member"] === 1 &&
      /Nobody takes over yet/.test(says(rulesA, "cannot_act")) &&
      /organizer run the team/.test(says(rulesA, "run")),
    short(rulesA),
  );
  const rulesB = (await ag(b, { do: "team-rules", team })).data;
  record(
    "B reads the same sentences and may not change them",
    rulesB?.i_may_change === false &&
      rulesB?.ask_who_takes_over === false &&
      Object.keys(rulesB?.answers || { none: 1 }).length === 0 &&
      says(rulesB, "cannot_act") === says(rulesA, "cannot_act"),
    short(rulesB),
  );
  const refusedB = await ag(b, {
    do: "team-rule-change",
    team,
    version: rulesB?.version,
    edits: [{ rule: "keeping.added", value: "team_keeps" }],
  });
  record(
    "B's change of a rule is refused, in words",
    !refusedB.ok && /Only those who run the team/.test(refusedB.why),
    refusedB.why,
  );
  // With someone else in the team, A names who takes over: one sentence pressed.
  const edits = [
    { rule: "cannot_act", value: { named: B.did, after_days: 30 } },
  ];
  const version = rulesA?.version;
  const preview = await ag(a, {
    do: "team-rule-preview",
    team,
    version,
    edits,
  });
  record(
    "before anything is signed, A is shown the one sentence that changes",
    preview.ok &&
      preview.data?.length === 1 &&
      preview.data[0].id === "cannot_act" &&
      /Nobody takes over yet/.test(preview.data[0].before) &&
      /takes over after 30 days/.test(preview.data[0].now),
    `${preview.why} ${short(preview.data)}`,
  );
  const changed = await ag(a, {
    do: "team-rule-change",
    team,
    version,
    edits,
  });
  record("A changes it", changed.ok, `${changed.why} ${short(changed.data)}`);
  const named = await until(async () => {
    const [ra, rb] = [
      (await ag(a, { do: "team-rules", team })).data,
      (await ag(b, { do: "team-rules", team })).data,
    ];
    return /takes over after 30 days/.test(says(ra, "cannot_act")) &&
      /takes over after 30 days/.test(says(rb, "cannot_act")) &&
      ra?.ask_who_takes_over === false &&
      ra?.answers?.cannot_act?.named === B.did
      ? ra
      : null;
  }, 600);
  record(
    "the new version is in force in both Vaults: someone is named to take over",
    named.ok,
    `${named.secs} s ${short((await ag(b, { do: "team-rules", team })).data)}`,
  );
  // A change made against the version that was replaced is refused.
  const stale = await ag(a, {
    do: "team-rule-change",
    team,
    version,
    edits: [{ rule: "keeping.added", value: "team_keeps" }],
  });
  record(
    "a change made against the version before is refused, in words",
    !stale.ok && /changed while this was open/.test(stale.why),
    stale.why,
  );
  // A change shown to the team first: the rule is one more sentence to change.
  const before = (await ag(a, { do: "team-rules", team })).data;
  record(
    "the rule is offered, and says a change is made as soon as enough have signed",
    before?.answers?.objection === "said" &&
      /as soon as enough have signed/.test(says(before, "objection")),
    short(before?.answers),
  );
  const showFirst = await ag(a, {
    do: "team-rule-change",
    team,
    version: before?.version,
    edits: [{ rule: "objection", value: { notice_days: 2, holds_days: 7 } }],
  });
  const stated = await until(async () => {
    const [ra, rb] = [
      (await ag(a, { do: "team-rules", team })).data,
      (await ag(b, { do: "team-rules", team })).data,
    ];
    return /shown to the team for 2 days/.test(says(ra, "objection")) &&
      /shown to the team for 2 days/.test(says(rb, "objection"))
      ? ra
      : null;
  }, 600);
  record(
    "A changes it: both Vaults say a change is shown to the team for 2 days, 7 with an objection",
    showFirst.ok &&
      stated.ok &&
      stated.got?.answers?.objection?.holds_days === 7,
    `${showFirst.why} ${stated.secs} s ${short(stated.got?.answers)}`,
  );
  if (!stated.ok) return;
  const give = await ag(a, {
    do: "team-change",
    team,
    change: { act: "give_role", member: B.did, role: "organizer" },
  });
  record(
    "A gives B a role, signed by enough: it is not made at once",
    give.ok && give.data?.placed === false,
    `${give.why} ${short(give.data)}`,
  );
  const proposal = give.data?.proposal;
  const changeOn = async (port) =>
    (await teamOn(port))?.changes?.find((c) => c.proposal === proposal);
  const both = async (test) => {
    const [ca, cb] = [await changeOn(a), await changeOn(b)];
    return test(ca) && test(cb) ? ca : null;
  };
  const isShown = await until(
    () => both((c) => c?.shown?.state === "shown" && c.shown.days === 2),
    600,
  );
  record(
    "A's Vault shows it to the team by itself, and both Vaults say it is shown for 2 days",
    isShown.ok && isShown.got?.have === isShown.got?.needed,
    `${isShown.secs} s ${short(await changeOn(a))} ${short(await changeOn(b))}`,
  );
  if (!isShown.ok) return;
  // What someone thinks of it, said beside it: in nobody's count.
  const concern = await ag(b, {
    do: "team-change-signal",
    team,
    proposal,
    says: "concern",
    words: "Can this wait a week?",
  });
  const heard = await until(
    () =>
      both(
        (c) =>
          c?.signals?.length === 1 &&
          c.signals[0].by === B.did &&
          c.signals[0].says === "concern" &&
          c.signals[0].words === "Can this wait a week?",
      ),
    600,
  );
  record(
    "B says a concern in words: both Vaults show it beside the change, and nothing about the change moves",
    concern.ok &&
      heard.ok &&
      heard.got?.shown?.days === 2 &&
      heard.got?.have === 1,
    `${concern.why} ${heard.secs} s ${short((await changeOn(a))?.signals)}`,
  );
  const support = await ag(b, {
    do: "team-change-signal",
    team,
    proposal,
    says: "support",
  });
  const replaced = await until(
    () =>
      both(
        (c) =>
          c?.signals?.length === 1 &&
          c.signals[0].says === "support" &&
          !c.signals[0].words,
      ),
    600,
  );
  const junk = await ag(b, {
    do: "team-change-signal",
    team,
    proposal,
    says: "maybe",
  });
  record(
    "said again, the later one stands; a word that is none of the three is refused",
    support.ok &&
      replaced.ok &&
      !junk.ok &&
      /support, concern or objection/.test(junk.why),
    `${support.why} ${replaced.secs} s ${junk.why}`,
  );
  const objects = await ag(b, {
    do: "team-change-object",
    team,
    proposal,
    object: true,
  });
  const objected = await until(
    () =>
      both((c) => c?.shown?.days === 7 && c.shown.objections?.includes(B.did)),
    600,
  );
  record(
    "B objects: both Vaults say so, and it is shown for 7 days",
    objects.ok && objected.ok,
    `${objects.why} ${objected.secs} s ${short((await changeOn(a))?.shown)}`,
  );
  const withdraws = await ag(b, {
    do: "team-change-object",
    team,
    proposal,
    object: false,
  });
  const withdrawn = await until(
    () => both((c) => c?.shown?.days === 2 && c.shown.objections?.length === 0),
    600,
  );
  record(
    "B withdraws: 2 days again in both",
    withdraws.ok && withdrawn.ok,
    `${withdraws.why} ${withdrawn.secs} s ${short((await changeOn(a))?.shown)}`,
  );
  // Its days count from when B's Vault had seen it, by the nodes' time.
  const timed = await until(
    () => both((c) => typeof c?.shown?.from === "number"),
    // Each node writes what it holds once in ten minutes, and a start
    // needs both: two rounds and a restart of one node fit in this.
    1800,
    10000,
  );
  const off = Math.abs(
    (timed.got?.shown?.from || 0) - (Date.now() + 2 * 86400e3),
  );
  record(
    "the nodes give its showing a start: both Vaults name the same day it can be made from, two days on",
    timed.ok &&
      off < 3600e3 &&
      (await changeOn(b))?.shown?.from === timed.got?.shown?.from,
    `${timed.secs} s off by ${Math.round(off / 1000)} s ${short((await changeOn(a))?.shown)}`,
  );
  // Signed by every person in the team, it is made at once.
  const signs = await ag(b, { do: "team-sign", team, proposal });
  const roleOf = async (port) =>
    (await teamOn(port))?.people?.find((p) => p.did === B.did)?.roles || [];
  const made = await until(
    async () =>
      (await roleOf(a)).includes("organizer") &&
      (await roleOf(b)).includes("organizer") &&
      !(await changeOn(a)) &&
      !(await changeOn(b)),
    600,
  );
  record(
    "B signs too: every person has signed, so it is made at once in both Vaults",
    signs.ok && made.ok,
    `${signs.why} ${short(signs.data)} ${made.secs} s ${short(await roleOf(a))}`,
  );
  if (!made.ok) return;
  // The team's name, and how many it takes to change it: sentences like the others.
  const rulesOn = async (port) =>
    (await ag(port, { do: "team-rules", team })).data;
  const waitingOn = async (port) =>
    ((await teamOn(port))?.changes || []).find((c) => c.proposal !== proposal);
  const naming = await rulesOn(a);
  record(
    "the team's name is a sentence A can change, and changing it is counted as changing the agreement",
    naming?.answers?.title === "Started alone" &&
      /is called .Started alone.\./.test(says(naming, "title")) &&
      /is counted as changing this agreement/.test(
        says(naming, "needed.name"),
      ) &&
      naming.answers["needed.name"] ===
        naming.answers["needed.change_agreement"],
    short(naming?.answers),
  );
  // Every person signs a change: it is made at once, shown first or not.
  const bothSign = async (edits) => {
    const asked = await ag(a, {
      do: "team-rule-change",
      team,
      version: (await rulesOn(a))?.version,
      edits,
    });
    if (!asked.ok) return { asked, seen: { ok: false }, signed: { ok: false } };
    if (asked.data?.placed)
      return { asked, seen: { ok: true }, signed: { ok: true } };
    const seen = await until(() => waitingOn(b), 600);
    const signed = seen.ok
      ? await ag(b, { do: "team-sign", team, proposal: seen.got.proposal })
      : { ok: false, why: "B never saw it" };
    return { asked, seen, signed };
  };
  // B was named to take over and now runs the team too: the team would
  // refuse any new version that still names B, so the Vault says so
  // before anything is signed, and asks again who takes over.
  const blocked = await ag(a, {
    do: "team-rule-change",
    team,
    version: naming?.version,
    edits: [{ rule: "needed.name", value: 1 }],
  });
  record(
    "with the person named to take over now running the team too, a change is refused in words and the page asks who takes over",
    !blocked.ok &&
      /Choose who takes over first/.test(blocked.why) &&
      naming?.ask_who_takes_over === true &&
      !(await waitingOn(b)),
    `${blocked.why} ask=${naming?.ask_who_takes_over}`,
  );
  const others = await bothSign([
    { rule: "cannot_act", value: { the_others: true, after_days: 30 } },
  ]);
  const othersDo = await until(async () => {
    const [ra, rb] = [await rulesOn(a), await rulesOn(b)];
    return /the others can replace them after 30 days/.test(
      says(ra, "cannot_act"),
    ) &&
      says(rb, "cannot_act") === says(ra, "cannot_act") &&
      ra.ask_who_takes_over === false
      ? ra
      : null;
  }, 600);
  record(
    "A chooses that the others replace someone who cannot take part, B signs: both Vaults say so and nothing is asked",
    others.asked.ok && others.signed.ok && othersDo.ok,
    `${others.asked.why} ${others.signed.why} ${othersDo.secs} s ${says(await rulesOn(b), "cannot_act")}`,
  );
  if (!othersDo.ok) return;
  const count = await bothSign([{ rule: "needed.name", value: 1 }]);
  const counted = await until(async () => {
    const [ra, rb] = [await rulesOn(a), await rulesOn(b)];
    return /^Any one of .* can change the team's name or what it calls itself\.$/.test(
      says(ra, "needed.name"),
    ) &&
      says(rb, "needed.name") === says(ra, "needed.name") &&
      ra.answers["needed.name"] === 1
      ? ra
      : null;
  }, 600);
  record(
    "A gives a change of name a count of its own, B is shown that sentence and signs: both Vaults say any one of them can rename the team",
    count.asked.ok &&
      count.signed.ok &&
      /change the team's name/.test(
        JSON.stringify(count.seen.got || "change the team's name"),
      ) &&
      counted.ok,
    `${count.asked.why} ${count.signed.why} ${counted.secs} s ${short(count.seen.got)} ${says(await rulesOn(b), "needed.name")}`,
  );
  if (!counted.ok) return;
  const renamedTo = "Renamed together";
  const rename = await ag(a, {
    do: "team-rule-change",
    team,
    version: counted.got.version,
    edits: [{ rule: "title", value: renamedTo }],
  });
  const shownB = await until(async () => {
    const c = await waitingOn(b);
    return c && JSON.stringify(c).includes(renamedTo) ? c : null;
  }, 600);
  record(
    "A renames the team: A's signature is enough by that count, it is shown to the team first, and B reads the new name in the change",
    rename.ok &&
      rename.data?.placed === false &&
      shownB.ok &&
      shownB.got.have === 1 &&
      shownB.got.needed === 1,
    `${rename.why} ${short(rename.data)} ${shownB.secs} s ${short(shownB.got)}`,
  );
  const signsName = shownB.ok
    ? await ag(b, { do: "team-sign", team, proposal: shownB.got.proposal })
    : { ok: false, why: "B never saw it" };
  const renamed = await until(async () => {
    const [ta, tb] = [await teamOn(a), await teamOn(b)];
    return ta?.title === renamedTo && tb?.title === renamedTo ? ta : null;
  }, 600);
  const after = await rulesOn(b);
  record(
    "B signs too: both Vaults call the team by its new name, and every other sentence reads as before",
    signsName.ok &&
      renamed.ok &&
      after?.sentences
        ?.filter((s) => s.id !== "title")
        .every((s) => says(counted.got, s.id) === s.says),
    `${signsName.why} ${renamed.secs} s ${(await teamOn(b))?.title}`,
  );
}

// ── Agreement blocks leg (--phase=blocks) ────────────────────────────────
// Two throwaway staging identities, A and B. The agreements are the ones
// the builder's own tests write (src-tauri/src/fixtures/builder_combinations.json),
// with the two of them named, saved as the builder's Next saves a draft.
async function runBlocksLeg() {
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=blocks needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances)",
    );
  const fs = await import("node:fs");
  const os = await import("node:os");
  const path = await import("node:path");
  let testKey = process.env.VAULT_MATRIX_TEST_KEY || "";
  if (!testKey) {
    try {
      testKey = fs
        .readFileSync(
          `${process.env.HOME}/.config/flowsta/staging-test-key`,
          "utf8",
        )
        .trim();
    } catch {
      /* none */
    }
  }
  if (!testKey) {
    record("the staging test key is on this machine", false);
    return;
  }
  const cases = JSON.parse(
    fs.readFileSync(
      new URL(
        "../src-tauri/src/fixtures/builder_combinations.json",
        import.meta.url,
      ),
      "utf8",
    ),
  );
  const stamp = Date.now();
  const short = (v) => JSON.stringify(v ?? null).slice(0, 260);
  const make = async (port, tag) => {
    const made = await vaultFetch(port, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password: `Matrix-blocks-${randomHash().slice(0, 12)}!`,
        email: `matrix-blocks-${tag}-${stamp}@example.com`,
        display_name: `Matrix Blocks ${tag.toUpperCase()}`,
      },
    });
    record(
      `${tag.toUpperCase()} created on staging`,
      made.status === 200 && !!made.data?.agent_pub_key,
      `${made.status} ${made.data?.error || ""} ${made.data?.description || ""}`,
    );
    if (made.status !== 200) return null;
    record(
      `conductor ready after ${tag.toUpperCase()}`,
      await waitConductorReady(port, 180),
    );
    return made.data;
  };
  const A = await make(a, "a");
  const B = await make(b, "b");
  if (!A || !B) return;

  const ag = async (port, body) => {
    const r = await vaultFetch(port, "/dev/agreement", {
      method: "POST",
      body,
    });
    return {
      ok: r.status === 200,
      data: r.data?.data,
      why: r.data?.description || "",
    };
  };
  const round = (port) => ag(port, { do: "round" });
  const open = async (port, key) => (await ag(port, { do: "open", key })).data;
  const detail = async (port, key) => (await open(port, key))?.detail;
  const rowOf = async (port, key) =>
    ((await ag(port, { do: "list" })).data || []).find(
      (row) => row.key === key,
    );
  const news = async (port) => (await ag(port, { do: "news" })).data?.count;
  const until = async (test, secs = 120) => {
    const t0 = Date.now();
    for (;;) {
      await round(a);
      await round(b);
      const got = await test();
      if (got)
        return { ok: true, secs: Math.round((Date.now() - t0) / 1000), got };
      if (Date.now() - t0 > secs * 1000) return { ok: false, secs, got };
      await new Promise((r) => setTimeout(r, 3000));
    }
  };
  const both = async (key, state, secs = 120) =>
    until(async () => {
      const [ra, rb] = [await rowOf(a, key), await rowOf(b, key)];
      return ra?.state === state && rb?.state === state ? true : null;
    }, secs);
  const states = async (key) =>
    `A ${(await rowOf(a, key))?.state} B ${(await rowOf(b, key))?.state}`;
  // A document the builder wrote, with A as the first person and B as the
  // second. Blocks that name a third identity are left out.
  const named = (name, change = (d) => d) => {
    const found = cases.find((c) => c.name === name);
    if (!found) throw new Error(`no builder case named "${name}"`);
    const text = JSON.stringify(found.document)
      .replaceAll("did:flowsta:ME", A.did)
      .replaceAll("did:flowsta:DANA", B.did);
    const doc = JSON.parse(text);
    doc.blocks = doc.blocks.filter(
      (block) => !JSON.stringify(block).includes("did:flowsta:HELPER"),
    );
    return change(doc) || doc;
  };
  // The builder's Next, then "Sign and send" (or the unsigned send).
  const sendDoc = async (port, document, title, sign = true) => {
    document.title = title;
    const saved = await ag(port, { do: "save", document });
    const draft = saved.data?.key;
    const before = draft ? await detail(port, draft) : null;
    const final = draft
      ? await ag(port, { do: "final", key: draft, sign })
      : { why: saved.why };
    return {
      key: final.data?.key,
      draft,
      checked: before?.checked,
      problems: final.data?.problems,
      why: saved.why || final.why,
    };
  };
  // Sent by A, signed by B, in force on both.
  const inForce = async (document, title) => {
    const sent = await sendDoc(a, document, title);
    if (!sent.key) return { ok: false, why: `not sent: ${short(sent)}` };
    const got = await until(async () => rowOf(b, sent.key));
    if (!got.ok) return { ok: false, key: sent.key, why: "never reached B" };
    const signed = await ag(b, { do: "act", key: sent.key, act: "sign" });
    const done = await both(sent.key, "in_force");
    return {
      ok: signed.ok && done.ok,
      key: sent.key,
      checked: sent.checked,
      why: `${signed.why} ${done.ok ? "" : await states(sent.key)}`,
    };
  };

  // Both on a paid plan for the run: the free plan's two signatures a
  // month would end it after two agreements.
  const setPlan = async (who) => {
    const response = await fetch(`${API}/api/v1/test/plan`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-flowsta-test-key": testKey,
      },
      body: JSON.stringify({
        agent_pub_key: who.agent_pub_key,
        tier: "premium",
      }),
    });
    return response.status;
  };
  const plans = [await setPlan(A), await setPlan(B)];
  const quota = async (port) => (await ag(port, { do: "quota" })).data;
  const [qa, qb] = [await quota(a), await quota(b)];
  record(
    "the test door puts both on a paid plan for the run",
    plans.every((s) => s === 200) && qa?.limit > 2 && qb?.limit > 2,
    `${short(plans)} ${short(qa)} ${short(qb)}`,
  );
  if (!(qa?.limit > 2 && qb?.limit > 2)) return;

  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "matrix-blocks-"));
  const fileOf = (name, words) => {
    const at = path.join(tmp, name);
    fs.writeFileSync(at, words);
    return at;
  };

  // 1. Every block at once, as the builder writes it.
  const everything = named("everything, reversed", (doc) => {
    // Starts at once: what is promised can be done in this run.
    for (const block of doc.blocks)
      if (block.block === "dates") delete block.from;
  });
  const kinds = everything.blocks.map((block) => block.block);
  const all = await sendDoc(a, everything, "Every block at once");
  record(
    "a draft with every block passes the check on the last step, with nothing still to fill in",
    all.checked?.ok === true &&
      (all.checked?.problems || []).length === 0 &&
      (all.checked?.before_sending || []).length === 0,
    `${short(kinds)} ${short(all.checked?.problems)} ${short(all.checked?.before_sending)}`,
  );
  record("A signs and sends it", !!all.key, short(all));
  if (!all.key) return;
  const allAtB = await until(async () => rowOf(b, all.key));
  const [da, db] = [await detail(a, all.key), await detail(b, all.key)];
  record(
    "it reaches B as the same agreement: the same fingerprint, and B's check passes",
    allAtB.ok &&
      !!da?.row?.hash &&
      da.row.hash === db?.row?.hash &&
      db?.checked?.ok === true,
    `${allAtB.secs} s ${da?.row?.hash} ${db?.row?.hash} ${short(db?.checked?.problems)}`,
  );
  const said = (d) => JSON.stringify(d?.checked?.summary ?? null);
  record(
    "both are told the AI by name, and the same about which wins if the words and the rules disagree",
    said(da).includes("Scribe") &&
      said(db).includes("Scribe") &&
      da?.document?.if_words_and_rules_disagree === "rules" &&
      db?.document?.if_words_and_rules_disagree === "rules",
    `${said(da).length} ${said(db).length} chars; ${da?.document?.if_words_and_rules_disagree} ${db?.document?.if_words_and_rules_disagree}`,
  );
  const promiseId = "deliver_the_logo_as_a_vector_file";
  const waitingPromise = (db?.promises || []).find((p) => p.id === promiseId);
  record(
    "before it is in force, what is promised reads as not yet to do",
    waitingPromise?.state === "not_yet" && waitingPromise?.mine === true,
    short(waitingPromise),
  );
  const earlyDone = await ag(b, {
    do: "promise-done",
    key: all.key,
    promise: promiseId,
  });
  record("and B cannot say it is done yet", !earlyDone.ok, earlyDone.why);
  const allSigned = await ag(b, { do: "act", key: all.key, act: "sign" });
  const allIn = await both(all.key, "in_force");
  record(
    "B signs: in force on both",
    allSigned.ok && allIn.ok,
    `${allSigned.why} ${await states(all.key)}`,
  );
  if (allIn.ok) {
    const done = await ag(b, {
      do: "promise-done",
      key: all.key,
      promise: promiseId,
    });
    const seenDone = await until(async () => {
      const p = ((await detail(a, all.key))?.promises || []).find(
        (x) => x.id === promiseId,
      );
      return p?.state === "done" ? p : null;
    });
    record(
      "B says what it promised is done: A's Vault shows it done, by B, and A's to answer",
      done.ok &&
        seenDone.ok &&
        seenDone.got?.for_me === true &&
        seenDone.got?.done_by === B.did,
      `${done.why} ${seenDone.secs} s ${short(seenDone.got)}`,
    );
    const received = await ag(a, {
      do: "promise-answer",
      key: all.key,
      promise: promiseId,
    });
    const seenReceived = await until(async () => {
      const p = ((await detail(b, all.key))?.promises || []).find(
        (x) => x.id === promiseId,
      );
      return p?.state === "received" ? p : null;
    });
    record(
      "A says it was received: both read it so",
      received.ok && seenReceived.ok,
      `${received.why} ${seenReceived.secs} s`,
    );
    const reviewed = await ag(a, { do: "act", key: all.key, act: "review" });
    record(
      "A marks it as looked at again (the review block)",
      reviewed.ok,
      reviewed.why,
    );
    const proof = await ag(a, { do: "proof", key: all.key });
    let proofActs = [];
    try {
      const text = proof.data?.text || "";
      proofActs = [...text.matchAll(/"act"\s*:\s*"([a-z_]+)"/g)].map(
        (m) => m[1],
      );
    } catch {
      /* reported below */
    }
    record(
      "a proof file is saved from it, with the making and both signatures in it",
      proof.ok &&
        proofActs.includes("made") &&
        proofActs.filter((act) => act === "sign").length === 2,
      `${proof.why} ${short(proofActs)}`,
    );
    // Either may end it, with 14 days' notice.
    const ending = await ag(a, { do: "act", key: all.key, act: "end" });
    const seenEnding = await both(all.key, "ending");
    const endsAt = (await rowOf(b, all.key))?.ends_at;
    const days = endsAt ? (endsAt - Date.now()) / 86400000 : 0;
    record(
      'A ends it with 14 days of notice: both read "ending", until 14 days from now',
      ending.ok && seenEnding.ok && days > 13.9 && days < 14.1,
      `${ending.why} ${await states(all.key)} ${days.toFixed(2)} days`,
    );
  }

  // 2. Comments, what is new, a name asked for, and two promises.
  const talk = await sendDoc(
    a,
    named("promise: two promises, one each way"),
    "Two promises",
  );
  record(
    "A sends an agreement with a promise each way",
    !!talk.key,
    short(talk),
  );
  if (!talk.key) return;
  const newsB0 = await until(async () =>
    (await news(b)) >= 1 ? await rowOf(b, talk.key) : null,
  );
  record(
    "B's Vault counts it as new, and its row says it arrived",
    newsB0.ok && (newsB0.got?.news || []).some((n) => n.kind === "arrived"),
    `${newsB0.secs} s ${short(newsB0.got?.news)} count ${await news(b)}`,
  );
  const beforeLook = await news(b);
  await open(b, talk.key);
  const notLooked = await news(b);
  await ag(b, { do: "seen", key: talk.key });
  const looked = await news(b);
  record(
    "a read by a program leaves it new; B opening it clears it",
    notLooked === beforeLook && looked === beforeLook - 1,
    `${beforeLook} ${notLooked} ${looked}`,
  );
  const newsA0 = await news(a);
  const c1 = await ag(b, {
    do: "comment",
    key: talk.key,
    on: 2,
    text: "Five days is short for feedback.",
  });
  const c2 = await ag(b, {
    do: "comment",
    key: talk.key,
    on: 0,
    text: "Happy with the rest.",
  });
  const commentsAtA = await until(async () => {
    const row = await rowOf(a, talk.key);
    return (row?.comments || []).length === 2 ? row : null;
  });
  const fromB = (commentsAtA.got?.comments || []).filter(
    (c) => c.by === B.did && !c.by_me,
  );
  record(
    "B comments on clause 2 and on the whole agreement: A sees both, each where it was said, as B's",
    c1.ok &&
      c2.ok &&
      commentsAtA.ok &&
      fromB.length === 2 &&
      fromB.some(
        (c) => c.on === 2 && c.text === "Five days is short for feedback.",
      ) &&
      fromB.some((c) => c.on === 0 && c.text === "Happy with the rest."),
    `${c1.why} ${c2.why} ${commentsAtA.secs} s ${short(commentsAtA.got?.comments)}`,
  );
  record(
    "A's Vault counts the agreement once as new, and its row says B commented",
    (await news(a)) === newsA0 + 1 &&
      (commentsAtA.got?.news || []).some(
        (n) => n.kind === "commented" && n.who === B.did,
      ),
    `count ${await news(a)} ${short(commentsAtA.got?.news)}`,
  );
  await ag(a, { do: "seen", key: talk.key });
  const clearedA = (await rowOf(a, talk.key))?.news || [];
  record(
    "A opens it: nothing is new anymore",
    (await news(a)) === newsA0 && clearedA.length === 0,
    `count ${await news(a)} ${short(clearedA)}`,
  );
  const tooFar = await ag(b, {
    do: "comment",
    key: talk.key,
    on: 9,
    text: "On a clause that is not there.",
  });
  record(
    "a comment on a clause the agreement does not have is refused",
    !tooFar.ok,
    tooFar.why,
  );
  const answer = await ag(a, {
    do: "comment",
    key: talk.key,
    on: 2,
    text: "Ten days then, in the next version.",
  });
  const answerAtB = await until(async () => {
    const row = await rowOf(b, talk.key);
    return (row?.comments || []).length === 3 ? row : null;
  });
  record(
    "A answers under clause 2: B sees three comments, and that A commented",
    answer.ok &&
      answerAtB.ok &&
      (answerAtB.got?.news || []).some(
        (n) => n.kind === "commented" && n.who === A.did,
      ),
    `${answer.why} ${answerAtB.secs} s ${short(answerAtB.got?.news)}`,
  );
  // A asks B to sign with a certain name.
  const asked = await ag(a, {
    do: "ask_name",
    key: talk.key,
    whom: B.did,
    name: "Dana Whitfield",
  });
  const askAtB = await until(async () => {
    const me = ((await rowOf(b, talk.key))?.parties || []).find((p) => p.is_me);
    return (me?.asked || []).length ? await rowOf(b, talk.key) : null;
  });
  const meAtB = (askAtB.got?.parties || []).find((p) => p.is_me);
  record(
    "A asks B to sign as a certain name: B's Vault shows the ask on B's line and says so in what is new",
    asked.ok &&
      askAtB.ok &&
      meAtB?.asked?.[0]?.name === "Dana Whitfield" &&
      meAtB?.asked?.[0]?.by === A.did &&
      (askAtB.got?.news || []).some((n) => n.kind === "asked_name"),
    `${asked.why} ${askAtB.secs} s ${short(meAtB?.asked)} ${short(askAtB.got?.news)}`,
  );
  const talkSigned = await ag(b, {
    do: "act",
    key: talk.key,
    act: "sign",
    stated_name: "D. Whitfield",
  });
  const talkIn = await both(talk.key, "in_force");
  const lineOfB = async (port) =>
    ((await rowOf(port, talk.key))?.parties || []).find((p) => p.who === B.did);
  const [bAtA, bAtB] = [await lineOfB(a), await lineOfB(b)];
  record(
    "B signs with another name: in force, and both show the name B signed with",
    talkSigned.ok &&
      talkIn.ok &&
      bAtA?.signed_as === "D. Whitfield" &&
      bAtB?.signed_as === "D. Whitfield",
    `${talkSigned.why} ${await states(talk.key)} ${short(bAtA?.signed_as)} ${short(bAtB?.signed_as)}`,
  );
  const rowA = await rowOf(a, talk.key);
  record(
    "A's row says B signed and that it is in force",
    (rowA?.news || []).some((n) => n.kind === "signed" && n.who === B.did) &&
      (rowA?.news || []).some((n) => n.kind === "in_force"),
    short(rowA?.news),
  );
  const askLate = await ag(a, {
    do: "ask_name",
    key: talk.key,
    whom: B.did,
    name: "Someone Else",
  });
  record("A can no longer ask for a name", !askLate.ok, askLate.why);
  const late = await ag(b, {
    do: "comment",
    key: talk.key,
    on: 0,
    text: "After signing.",
  });
  const [ca, cb] = [await rowOf(a, talk.key), await rowOf(b, talk.key)];
  record(
    "once both signed nobody can comment, and the three comments still read on both",
    !late.ok &&
      ca?.can_comment === false &&
      cb?.can_comment === false &&
      (ca?.comments || []).length === 3 &&
      (cb?.comments || []).length === 3,
    `${late.why} ${ca?.can_comment} ${cb?.can_comment} ${(ca?.comments || []).length} ${(cb?.comments || []).length}`,
  );
  const talkProof = await ag(b, { do: "proof", key: talk.key });
  const talkText = talkProof.data?.text || "";
  record(
    "the proof file carries no comment and no ask for a name",
    talkProof.ok &&
      talkText.length > 0 &&
      !talkText.includes("Five days is short") &&
      !/"act"\s*:\s*"(comment|ask_name)"/.test(talkText) &&
      !talkText.includes("Dana Whitfield"),
    `${talkProof.why} ${talkText.length} chars`,
  );
  const talkPromises = (await detail(b, talk.key))?.promises || [];
  const ofB = talkPromises.find((p) => p.mine)?.id;
  const ofA = talkPromises.find((p) => p.for_me)?.id;
  record(
    "the two promises read on B's Vault as one of B's and one made to B",
    talkPromises.length === 2 && !!ofB && !!ofA && ofA !== ofB,
    short(
      talkPromises.map((p) => ({ id: p.id, mine: p.mine, for_me: p.for_me })),
    ),
  );
  if (talkIn.ok && ofA && ofB) {
    // B's promise, with a file handed over; A finds something wrong.
    const report = fileOf("report.txt", `The report of ${stamp}.\n`);
    const other = fileOf("other.txt", `Another file of ${stamp}.\n`);
    const doneB = await ag(b, {
      do: "promise-done",
      key: talk.key,
      promise: ofB,
      file: report,
    });
    const doneAtA = await until(async () => {
      const p = ((await detail(a, talk.key))?.promises || []).find(
        (x) => x.id === ofB,
      );
      return p?.state === "done" ? p : null;
    });
    record(
      "B says the report is sent, naming the file: A's Vault shows it done with the file's name",
      doneB.ok && doneAtA.ok && doneAtA.got?.handed?.name === "report.txt",
      `B's call ${doneB.ok ? "ok" : "refused"} ${doneB.why} ${doneAtA.secs} s ${short(doneAtA.got?.handed)}`,
    );
    const same = await ag(a, {
      do: "promise-check-file",
      key: talk.key,
      promise: ofB,
      path: report,
    });
    const differs = await ag(a, {
      do: "promise-check-file",
      key: talk.key,
      promise: ofB,
      path: other,
    });
    record(
      '"Check my copy": the very file is the same, another file is not',
      same.data?.same === true && differs.data?.same === false,
      `${same.why} ${short(same.data)} ${differs.why} ${short(differs.data)}`,
    );
    const wrong = await ag(a, {
      do: "promise-answer",
      key: talk.key,
      promise: ofB,
      problem: "Page 2 is missing.",
    });
    const wrongAtB = await until(async () => {
      const p = ((await detail(b, talk.key))?.promises || []).find(
        (x) => x.id === ofB,
      );
      return p?.state === "problem" ? p : null;
    });
    record(
      "A says something is wrong with it: B reads that, in A's words",
      wrong.ok &&
        wrongAtB.ok &&
        JSON.stringify(wrongAtB.got?.answers || []).includes(
          "Page 2 is missing.",
        ),
      `${wrong.why} ${wrongAtB.secs} s ${short(wrongAtB.got?.answers)}`,
    );
    const notMine = await ag(b, {
      do: "promise-done",
      key: talk.key,
      promise: ofA,
    });
    record("B cannot say A's promise is done", !notMine.ok, notMine.why);
    const doneA = await ag(a, {
      do: "promise-done",
      key: talk.key,
      promise: ofA,
    });
    const gotIt = await until(async () => {
      const p = ((await detail(b, talk.key))?.promises || []).find(
        (x) => x.id === ofA,
      );
      return p?.state === "done" ? p : null;
    });
    const thanks = gotIt.ok
      ? await ag(b, {
          do: "promise-answer",
          key: talk.key,
          promise: ofA,
        })
      : { ok: false, why: "never arrived" };
    const closed = await until(async () => {
      const p = ((await detail(a, talk.key))?.promises || []).find(
        (x) => x.id === ofA,
      );
      return p?.state === "received" ? p : null;
    });
    record(
      "the promise the other way: A says done, B says received, A reads it",
      doneA.ok && thanks.ok && closed.ok,
      `${doneA.why} ${thanks.why} ${closed.secs} s`,
    );
  }

  // 3. Definitions, bold, a list, references and a table; a person who
  //    signs for a company; a decline and a withdrawal.
  const defs = named(
    "a list of definitions and a clause that uses them",
    (doc) => {
      const roles = doc.blocks.find((block) => block.block === "parties").roles;
      roles.second_party = [
        { person: B.did, for: "Acme Pty Ltd", as: "Director" },
      ];
    },
  );
  const sentDefs = await sendDoc(a, defs, "Definitions and a company");
  const defsAtB = sentDefs.key
    ? await until(async () => rowOf(b, sentDefs.key))
    : { ok: false };
  const [fa, fb] = sentDefs.key
    ? [await detail(a, sentDefs.key), await detail(b, sentDefs.key)]
    : [null, null];
  const termsOf = (d) =>
    (d?.checked?.summary?.terms || [])
      .map((t) => `${t.term}@${t.defined_at}`)
      .sort();
  record(
    "a Definitions block: both Vaults list the same two defined terms and where each is defined",
    !!sentDefs.key &&
      defsAtB.ok &&
      sentDefs.checked?.ok === true &&
      termsOf(fa).length === 2 &&
      short(termsOf(fa)) === short(termsOf(fb)) &&
      termsOf(fa).some((t) => t.startsWith("Fee@")) &&
      termsOf(fa).some((t) => t.startsWith("Services@")),
    `${short(sentDefs)} ${short(termsOf(fa))} ${short(termsOf(fb))}`,
  );
  record(
    'both read a clause headed "Definitions" with each meaning in it',
    [fa, fb].every(
      (d) =>
        JSON.stringify(d?.checked?.summary ?? null).includes("Definitions") &&
        JSON.stringify(d?.checked?.summary ?? null).includes(
          "the amount the client pays the designer",
        ),
    ),
    `${JSON.stringify(fb?.checked?.summary?.in_order ?? null).slice(0, 200)}`,
  );
  const forOf = (row) =>
    (row?.parties || []).find((p) => p.who === B.did)?.signs_for?.[0];
  const [sa, sb] = [forOf(fa?.row), forOf(fb?.row)];
  record(
    "B is named as signing for a company, and as what: both show it on B's line before anyone signs",
    sa?.for === "Acme Pty Ltd" &&
      sa?.as === "Director" &&
      sb?.for === "Acme Pty Ltd" &&
      sb?.as === "Director",
    `${short(sa)} ${short(sb)}`,
  );
  const declined = defsAtB.ok
    ? await ag(b, {
        do: "act",
        key: sentDefs.key,
        act: "decline",
        note: "Not for a company.",
      })
    : { ok: false };
  const declinedBoth = defsAtB.ok
    ? await both(sentDefs.key, "declined")
    : { ok: false };
  const newsDeclined = (await rowOf(a, sentDefs.key))?.news || [];
  record(
    "B declines: both read it declined, and A's row says B declined",
    declined.ok &&
      declinedBoth.ok &&
      newsDeclined.some((n) => n.kind === "declined" && n.who === B.did),
    `${declined.why} ${sentDefs.key ? await states(sentDefs.key) : ""} ${short(newsDeclined)}`,
  );
  const rich = await sendDoc(
    a,
    named("bold, a list, references, a table and defined terms"),
    "Bold, a list and a table",
  );
  const richAtB = rich.key
    ? await until(async () => rowOf(b, rich.key))
    : { ok: false };
  const [ra, rb] = rich.key
    ? [await detail(a, rich.key), await detail(b, rich.key)]
    : [null, null];
  const order = (d) => JSON.stringify(d?.document ?? null);
  record(
    "bold, a three-deep list, references and a table: it passes the check, and both read the same fingerprint, terms and table",
    !!rich.key &&
      richAtB.ok &&
      rich.checked?.ok === true &&
      ra?.row?.hash === rb?.row?.hash &&
      short(termsOf(ra)) === short(termsOf(rb)) &&
      termsOf(ra).length > 0 &&
      order(ra).includes("Day Rate") &&
      order(rb).includes("Day Rate"),
    `${short(rich)} ${short(termsOf(rb))} ${order(rb).length} chars`,
  );
  const withdrawn = rich.key
    ? await ag(a, { do: "act", key: rich.key, act: "withdraw" })
    : { ok: false };
  const withdrawnBoth = rich.key
    ? await both(rich.key, "withdrawn")
    : { ok: false };
  const newsWithdrawn = rich.key ? (await rowOf(b, rich.key))?.news || [] : [];
  record(
    "A withdraws it: both read it withdrawn, and B's row says so",
    withdrawn.ok &&
      withdrawnBoth.ok &&
      newsWithdrawn.some((n) => n.kind === "withdrawn"),
    `${withdrawn.why} ${rich.key ? await states(rich.key) : ""} ${short(newsWithdrawn)}`,
  );

  // 4. An attached file, and an ending only one side may make.
  const oneSide = named("ending: one side, no notice");
  const draftKey = (
    await ag(a, {
      do: "save",
      document: { ...oneSide, title: "A file and one side's ending" },
    })
  ).data?.key;
  const brief = fileOf("brief.txt", `The brief of ${stamp}.\n`);
  const notBrief = fileOf(
    "brief-edited.txt",
    `The brief of ${stamp}, edited.\n`,
  );
  const attached = await ag(a, { do: "attach", key: draftKey, path: brief });
  record(
    "A attaches a file to the draft: the Vault hands back its name and fingerprint",
    attached.ok &&
      attached.data?.name === "brief.txt" &&
      /^[0-9a-f]{64}$/.test(attached.data?.sha256 || ""),
    `${attached.why} ${short(attached.data)}`,
  );
  oneSide.attachments = [
    { name: attached.data?.name, sha256: attached.data?.sha256 },
  ];
  oneSide.title = "A file and one side's ending";
  // A file is part of the words: the builder asks which wins.
  oneSide.if_words_and_rules_disagree = "rules";
  const resaved = await ag(a, { do: "save", key: draftKey, document: oneSide });
  const sentFile = await ag(a, { do: "final", key: draftKey, sign: true });
  const fileKey = sentFile.data?.key;
  record(
    "A signs and sends it without a second check of its own copy",
    resaved.ok && !!fileKey,
    `${resaved.why} ${sentFile.why} ${short(sentFile.data?.problems)}`,
  );
  if (fileKey) {
    const fileAtB = await until(async () => rowOf(b, fileKey));
    const early = await ag(b, { do: "act", key: fileKey, act: "sign" });
    record(
      "B cannot sign before checking a copy of the file, and is told which file",
      fileAtB.ok && !early.ok && /brief\.txt/.test(early.why),
      `${fileAtB.secs} s ${early.why}`,
    );
    const wrongCopy = await ag(b, {
      do: "check_attachment",
      key: fileKey,
      name: "brief.txt",
      path: notBrief,
    });
    const stillNo = await ag(b, { do: "act", key: fileKey, act: "sign" });
    record(
      "a different file is told apart and does not count",
      wrongCopy.data?.same === false && !stillNo.ok,
      `${wrongCopy.why} ${short(wrongCopy.data)} ${stillNo.why}`,
    );
    const rightCopy = await ag(b, {
      do: "check_attachment",
      key: fileKey,
      name: "brief.txt",
      path: brief,
    });
    const nowSigns = await ag(b, { do: "act", key: fileKey, act: "sign" });
    const fileIn = await both(fileKey, "in_force");
    record(
      "the very file counts: B signs and it is in force on both",
      rightCopy.data?.same === true && nowSigns.ok && fileIn.ok,
      `${rightCopy.why} ${short(rightCopy.data)} ${nowSigns.why} ${await states(fileKey)}`,
    );
    if (fileIn.ok) {
      // Only the first party may end it.
      const recordsAtA = (await open(a, fileKey))?.kept?.records ?? 0;
      const notTheirs = await ag(b, { do: "act", key: fileKey, act: "end" });
      // Give B's record, if one was written, time to reach A.
      await until(
        async () =>
          ((await open(a, fileKey))?.kept?.records ?? 0) > recordsAtA
            ? true
            : null,
        45,
      );
      const [sa1, sb1] = [
        (await rowOf(a, fileKey))?.state,
        (await rowOf(b, fileKey))?.state,
      ];
      record(
        "the other side's ending does not end it: still in force on both",
        sa1 === "in_force" && sb1 === "in_force",
        `ok=${notTheirs.ok} ${notTheirs.why} A ${sa1} B ${sb1}`,
      );
      const theirs = await ag(a, { do: "act", key: fileKey, act: "end" });
      const ended = await both(fileKey, "ended");
      const newsEnded = (await rowOf(b, fileKey))?.news || [];
      record(
        "the side named ends it, with no notice: ended on both, and B's row says A ended it",
        theirs.ok &&
          ended.ok &&
          newsEnded.some((n) => n.kind === "ended" && n.who === A.did),
        `${theirs.why} ${await states(fileKey)} ${short(newsEnded)}`,
      );
    }
  }

  // 5. An ending both must sign, with 30 days' notice.
  const mutual = await inForce(
    named("ending: both must sign"),
    "Both must sign the ending",
  );
  record(
    "an agreement whose ending both must sign comes into force",
    mutual.ok,
    mutual.why,
  );
  if (mutual.ok) {
    const recordsAtB = (await open(b, mutual.key))?.kept?.records ?? 0;
    const one = await ag(a, { do: "act", key: mutual.key, act: "end" });
    const reached = await until(
      async () =>
        ((await open(b, mutual.key))?.kept?.records ?? 0) > recordsAtB
          ? true
          : null,
      90,
    );
    const [s1, s2] = [
      (await rowOf(a, mutual.key))?.state,
      (await rowOf(b, mutual.key))?.state,
    ];
    record(
      "one signature on the ending does not end it: in force on both once it has reached the other",
      one.ok && reached.ok && s1 === "in_force" && s2 === "in_force",
      `${one.why} reached ${reached.ok} A ${s1} B ${s2}`,
    );
    const two = await ag(b, { do: "act", key: mutual.key, act: "end" });
    const endingBoth = await both(mutual.key, "ending");
    const endsAt = (await rowOf(a, mutual.key))?.ends_at;
    const days = endsAt ? (endsAt - Date.now()) / 86400000 : 0;
    record(
      'the second does: both read "ending", until 30 days from now',
      two.ok && endingBoth.ok && days > 29.9 && days < 30.1,
      `${two.why} ${await states(mutual.key)} ${days.toFixed(2)} days`,
    );
  }

  // 6. A change, marked where it changed.
  const base = await inForce(named("words: two parts"), "Words in two parts");
  record(
    "an agreement of two parts of words comes into force",
    base.ok,
    base.why,
  );
  if (base.ok) {
    const suggestion = await ag(b, { do: "suggest", key: base.key });
    const draft = suggestion.data?.key
      ? await detail(b, suggestion.data.key)
      : null;
    const document = draft?.document
      ? JSON.parse(JSON.stringify(draft.document))
      : null;
    const clause = document?.blocks?.find((block) => block.block === "clause");
    const was = clause?.text;
    if (clause)
      clause.text = `${clause.text}\n\nAdded by the second party in the new version.`;
    const saved = document
      ? await ag(b, { do: "save", key: suggestion.data.key, document })
      : { ok: false, why: "no draft" };
    const sentNext = saved.ok
      ? await ag(b, { do: "final", key: suggestion.data.key, sign: true })
      : { why: saved.why };
    const next = sentNext.data?.key;
    const nextAtA = next
      ? await until(async () =>
          (await detail(a, next))?.row?.waiting_for_me ? true : null,
        )
      : { ok: false };
    const shown = next ? await detail(a, next) : null;
    record(
      "B suggests a change to the words: A has the new version to sign, with the version before it to show what changed",
      !!next &&
        nextAtA.ok &&
        !!shown?.before &&
        shown?.before_in_order != null &&
        JSON.stringify(shown?.document).includes("Added by the second party") &&
        !JSON.stringify(shown?.before).includes("Added by the second party") &&
        !!was,
      `${suggestion.why} ${saved.why} ${sentNext.why} ${short(sentNext.data?.problems)} before=${!!shown?.before}`,
    );
    const accept = next
      ? await ag(a, { do: "act", key: next, act: "sign" })
      : { ok: false };
    const replaced = next
      ? await until(async () => {
          const [x, y] = [
            (await detail(a, base.key))?.row,
            (await detail(b, base.key))?.row,
          ];
          return x?.state === "replaced" &&
            y?.state === "replaced" &&
            (await rowOf(b, next))?.state === "in_force"
            ? true
            : null;
        })
      : { ok: false };
    record(
      'A signs it: the new version is in force and the first reads "replaced" on both',
      accept.ok && replaced.ok,
      `${accept.why} ${replaced.secs} s`,
    );
  }

  // 7. Received, then a fault found later by the same person: it reads as
  //    a problem on both, and the earlier "received" is still told.
  const later = await inForce(
    named("promise: to one, by a date"),
    "Received, then a fault found later",
  );
  record(
    "an agreement with one promise from B to A comes into force",
    later.ok,
    later.why,
  );
  if (later.ok) {
    const one = async (port) =>
      ((await detail(port, later.key))?.promises || [])[0];
    const id = (await one(b))?.id;
    const done = await ag(b, {
      do: "promise-done",
      key: later.key,
      promise: id,
    });
    const atA = await until(async () =>
      (await one(a))?.state === "done" ? true : null,
    );
    const got = atA.ok
      ? await ag(a, { do: "promise-answer", key: later.key, promise: id })
      : { ok: false, why: "never arrived" };
    const receivedAtB = await until(async () =>
      (await one(b))?.state === "received" ? true : null,
    );
    record(
      "B says done, A says received, B reads it received",
      done.ok && got.ok && receivedAtB.ok,
      `${done.why} ${got.why} ${receivedAtB.secs} s`,
    );
    // A second later by A's clock, so the two answers are in order.
    await new Promise((r) => setTimeout(r, 1500));
    const fault = await ag(a, {
      do: "promise-answer",
      key: later.key,
      promise: id,
      problem: "The colors are off.",
    });
    const faultAtB = await until(async () => {
      const p = await one(b);
      return p?.state === "problem" ? p : null;
    });
    const mine = await one(a);
    const told = (p) =>
      (p?.answers || []).find((x) => x.problem === "The colors are off.");
    record(
      "A then says something is wrong: both read a problem, in A's words",
      fault.ok && faultAtB.ok && mine?.state === "problem" && !!told(mine),
      `${fault.why} ${faultAtB.secs} s ${short(mine?.answers)}`,
    );
    record(
      'both are still told when A had said "received", beside the fault',
      typeof told(mine)?.received_before === "number" &&
        told(mine).received_before < told(mine).at &&
        told(faultAtB.got)?.received_before === told(mine).received_before,
      `${short(told(mine))} ${short(told(faultAtB.got))}`,
    );
    const again = await ag(b, {
      do: "promise-done",
      key: later.key,
      promise: id,
    });
    const fresh = await until(async () => {
      const p = await one(a);
      return p?.state === "done" && (p.answers || []).length === 0 ? p : null;
    });
    record(
      "B says done again: a new hand-over, with no answer yet on either side",
      again.ok && fresh.ok,
      `${again.why} ${fresh.secs} s ${short((await one(a))?.answers)}`,
    );
  }

  // 8. A reference to a block that is no longer there: it cannot be sent.
  const dangling = named(
    "bold, a list, references, a table and defined terms",
    (doc) => {
      doc.blocks = doc.blocks.filter((block) => block.block !== "table");
    },
  );
  const notSent = await sendDoc(a, dangling, "A reference to nothing");
  const saidWhy = JSON.stringify([
    notSent.checked?.problems,
    notSent.checked?.before_sending,
    notSent.problems,
    notSent.why,
  ]);
  record(
    "a draft whose words refer to a removed block is not sent, and the reference is named",
    !notSent.key && /rates/.test(saidWhy),
    `${short(notSent)} ${saidWhy.slice(0, 300)}`,
  );

  // 9. A draft a program wrote, with a file its maker has never checked.
  const report = fileOf("report.txt", `The report of ${stamp}.\n`);
  const crypto = await import("node:crypto");
  const sha256 = crypto
    .createHash("sha256")
    .update(fs.readFileSync(report))
    .digest("hex");
  const written = named("words: with a heading", (doc) => {
    doc.attachments = [{ name: "report.txt", sha256 }];
  });
  const programDraft = (
    await ag(a, {
      do: "save",
      document: { ...written, title: "A file its maker has not checked" },
    })
  ).data?.key;
  const unchecked = await ag(a, { do: "final", key: programDraft, sign: true });
  record(
    "its maker cannot sign and send it before checking their copy of the file, and is told which file",
    !!programDraft &&
      !unchecked.data?.key &&
      /report\.txt/.test(
        `${unchecked.why} ${JSON.stringify(unchecked.data?.problems ?? null)}`,
      ),
    `${unchecked.why} ${short(unchecked.data)}`,
  );
  const ownCopy = await ag(a, {
    do: "check_attachment",
    key: programDraft,
    name: "report.txt",
    path: report,
  });
  const nowSent = await ag(a, { do: "final", key: programDraft, sign: true });
  record(
    "once their copy is checked as the very file, it is signed and sent",
    ownCopy.data?.same === true && !!nowSent.data?.key,
    `${ownCopy.why} ${short(ownCopy.data)} ${nowSent.why} ${short(nowSent.data?.problems)}`,
  );
  fs.rmSync(tmp, { recursive: true, force: true });
}

// ── Signing v1.7 with two devices (--phase=v17-devices) ──────────────────
// One identity on two devices that move to signing v1.7 at different
// times. Both instances start with VAULT_TEST_HOLD_V17=1 (debug builds
// only), so each writes on v1.6 until the leg lets it go. Held true all the
// way: each device lists every signature of the identity exactly once,
// whichever of the two networks it was written on and whichever each
// device writes on at that moment.
async function signingMoveDevicesLeg() {
  console.log(
    "\n── Signing v1.7: two devices of one identity, moving at different times",
  );
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b)
    throw new Error(
      "--phase=v17-devices needs VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT (two FRESH instances started with VAULT_TEST_HOLD_V17=1)",
    );
  let testKey = process.env.VAULT_MATRIX_TEST_KEY || "";
  if (!testKey) {
    try {
      testKey = (await import("node:fs"))
        .readFileSync(
          `${process.env.HOME}/.config/flowsta/staging-test-key`,
          "utf8",
        )
        .trim();
    } catch {
      /* none */
    }
  }
  if (!testKey) {
    record("the staging test key is on this machine", false);
    return;
  }
  const op = async (port, body) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body })).data ||
    {};
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (fn, secs, every = 5000) => {
    const end = Date.now() + secs * 1000;
    while (Date.now() < end) {
      try {
        if (await fn()) return true;
      } catch {
        /* not yet */
      }
      await sleep(every);
    }
    return false;
  };
  const signOn = async (port, fileHash) => {
    const sub = await vaultFetch(port, "/sign-document", {
      method: "POST",
      body: { ...signBody(fileHash), job: true },
    });
    if (sub.status !== 200 || !sub.data?.job_id)
      return {
        stage: "failed",
        error: `${sub.status} ${JSON.stringify(sub.data)}`,
      };
    let last = {};
    await until(
      async () => {
        last =
          (await vaultFetch(port, `/op-status/${sub.data.job_id}`)).data || {};
        return last.stage === "done" || last.stage === "failed";
      },
      360,
      2000,
    );
    return last;
  };
  // An answer that says the other devices were not read this time (the
  // network read ran out of time) is this device's own list: asked again.
  const sigsOn = async (port) => {
    let data = {};
    for (let i = 0; i < 6; i++) {
      data = (await vaultFetch(port, "/signatures")).data || {};
      if (data.other_devices_read !== false) break;
      await sleep(10_000);
    }
    return data.signatures || [];
  };
  const lines = async (port) => op(port, { op: "signing-lines" });
  // How many rows each device lists for each file: 1 everywhere is the rule.
  const counts = async (port, hashes) => {
    const list = await sigsOn(port);
    return hashes.map((h) => list.filter((x) => x.file_hash === h).length);
  };
  const once = async (port, hashes) =>
    (await counts(port, hashes)).every((n) => n === 1);
  const both = async (hashes) =>
    `A ${JSON.stringify(await counts(a, hashes))} B ${JSON.stringify(await counts(b, hashes))}`;
  // Stays true for a while: a copy arriving late must not add a row.
  const steady = async (hashes, secs) => {
    const end = Date.now() + secs * 1000;
    while (Date.now() < end) {
      for (const [name, port] of [
        ["A", a],
        ["B", b],
      ]) {
        const c = await counts(port, hashes);
        if (!c.every((n) => n === 1))
          return {
            ok: false,
            detail: `${name} ${JSON.stringify(c)} after ${Math.round(secs - (end - Date.now()) / 1000)} s`,
          };
      }
      await sleep(20_000);
    }
    return { ok: true, detail: `${secs} s` };
  };

  for (const port of [a, b]) {
    const st = await vaultFetch(port, "/status");
    if (st.data?.initialized !== false) {
      record(
        `v1.7 devices leg skipped - the instance on ${port} already holds an identity`,
        false,
      );
      return;
    }
  }
  const [pwA, pwB] = [
    `Matrix-v17-a-${randomHash().slice(0, 10)}!`,
    `Matrix-v17-b-${randomHash().slice(0, 10)}!`,
  ];
  const [h1, h2, h3, h4, h5] = [
    randomHash(),
    randomHash(),
    randomHash(),
    randomHash(),
    randomHash(),
  ];

  // 1. One identity on two devices, both writing on v1.6.
  const created = await vaultFetch(a, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: pwA,
      email: `matrix-v17-${Date.now()}@example.com`,
      display_name: "Matrix v17",
    },
  });
  record(
    "A: identity created",
    created.status === 200 && !!created.data?.phrase,
    `${created.status} ${created.data?.description || ""}`,
  );
  if (created.status !== 200) return;
  record(
    "A: conductor and cells ready",
    (await waitConductorReady(a, 240)) && (await waitCellsReady(a, 300)) >= 0,
  );
  const stA = await op(a, { op: "status" });
  const code = (await op(b, { op: "pair-begin", password: pwB })).code;
  const claim = await op(a, { op: "pair-claim", code: code || "" });
  record(
    "B: asks to join with a code and A names it",
    !!claim.intro?.install_id,
    JSON.stringify(claim).slice(0, 200),
  );
  record(
    "A: approves",
    (await op(a, { op: "pair-approve" })).approved === true,
  );
  record(
    "B: holds the identity, its conductor ready",
    (await until(
      async () => (await op(b, { op: "status" })).unlocked === true,
      90,
    )) &&
      (await until(
        async () =>
          (await op(b, { op: "status" })).conductor?.status === "ready",
        240,
      )),
  );
  const stB = await op(b, { op: "status" });
  record(
    "B: the same identity, a conductor key of its own",
    stB.agent_pub_key === stA.agent_pub_key && stB.own_conductor_key === true,
    JSON.stringify({
      a: stA.agent_pub_key,
      b: stB.agent_pub_key,
      own: stB.own_conductor_key,
    }),
  );
  // A current build goes straight to v1.7 from whichever DNA it writes on;
  // the pass to v1.6 runs only when a test asks. Asked here, so the leg
  // covers the move from v1.6, the DNA every Vault 1.8 writes on.
  const onV16 = await until(
    async () =>
      (await op(a, { op: "v16-release" })).switched === true &&
      (await op(b, { op: "v16-release" })).switched === true,
    900,
    10_000,
  );
  const [la, lb] = [await lines(a), await lines(b)];
  record(
    "both write on signing v1.6, and the move to v1.7 is held",
    onV16 && la.writes_on === "1.6" && lb.writes_on === "1.6",
    JSON.stringify({ a: la, b: lb }),
  );
  if (la.v17 || lb.v17) {
    record(
      "the instances were started with VAULT_TEST_HOLD_V17=1",
      false,
      "a device already writes on v1.7",
    );
    return;
  }

  // 2. Each signs on v1.6; each lists both.
  const s1 = await signOn(a, h1);
  const s2 = await signOn(b, h2);
  record(
    "A and B each sign a file on v1.6",
    s1.stage === "done" && s2.stage === "done",
    `${JSON.stringify(s1).slice(0, 160)} ${JSON.stringify(s2).slice(0, 160)}`,
  );
  record(
    "each lists both signatures once",
    await until(
      async () => (await once(a, [h1, h2])) && (await once(b, [h1, h2])),
      600,
    ),
    await both([h1, h2]),
  );

  // 3. A moves. B has not.
  const t3 = Date.now();
  record(
    "A: let go, it carries what it wrote and its writes go to v1.7",
    await until(
      async () => (await op(a, { op: "v17-release" })).switched === true,
      900,
      10_000,
    ),
    `${Math.round((Date.now() - t3) / 1000)} s ${JSON.stringify(await lines(a))}`,
  );
  record(
    "B: still writes on v1.6",
    (await lines(b)).writes_on === "1.6",
    JSON.stringify(await lines(b)),
  );
  record(
    "one moved, one not: each still lists both signatures once",
    await until(
      async () => (await once(a, [h1, h2])) && (await once(b, [h1, h2])),
      600,
    ),
    await both([h1, h2]),
  );
  const held3 = await steady([h1, h2], 180);
  record(
    "and it stays so while the copies spread (3 min)",
    held3.ok,
    held3.detail,
  );

  // 4. New signatures on each side of the move. A paid plan for the month,
  // through the staging test door: the free plan's two are used.
  const plan = await fetch(`${API}/api/v1/test/plan`, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      "x-flowsta-test-key": testKey,
    },
    body: JSON.stringify({
      agent_pub_key: created.data?.agent_pub_key || stA.agent_pub_key,
      tier: "premium",
    }),
  });
  record(
    "the test door puts the identity on a paid plan for the rest of the run",
    plan.status === 200,
    `${plan.status} ${JSON.stringify(await plan.json().catch(() => null))}`,
  );
  for (const port of [a, b])
    await vaultFetch(port, "/dev/agreement", {
      method: "POST",
      body: { do: "quota" },
    });
  const s3 = await signOn(a, h3);
  record(
    "A: signs a file on v1.7",
    s3.stage === "done",
    JSON.stringify(s3).slice(0, 200),
  );
  const onA3 = (await sigsOn(a)).find((x) => x.file_hash === h3);
  record(
    "A: lists it as written on v1.7",
    /^flowsta_signing_v1_7/.test(String(onA3?.signing_app_id ?? "")),
    String(onA3?.signing_app_id),
  );
  record(
    "B, still on v1.6, lists what A signed on v1.7, once",
    await until(async () => once(b, [h1, h2, h3]), 900),
    await both([h1, h2, h3]),
  );
  const s4 = await signOn(b, h4);
  record(
    "B: signs a file on v1.6 after A moved",
    s4.stage === "done",
    JSON.stringify(s4).slice(0, 200),
  );
  record(
    "A, on v1.7, lists what B signed on v1.6, once",
    await until(async () => once(a, [h1, h2, h3, h4]), 900),
    await both([h1, h2, h3, h4]),
  );

  // 5. B moves too.
  const t5 = Date.now();
  record(
    "B: let go, it carries what it wrote and its writes go to v1.7",
    await until(
      async () => (await op(b, { op: "v17-release" })).switched === true,
      900,
      10_000,
    ),
    `${Math.round((Date.now() - t5) / 1000)} s ${JSON.stringify(await lines(b))}`,
  );
  record(
    "both moved: each lists all four signatures once",
    await until(
      async () =>
        (await once(a, [h1, h2, h3, h4])) && (await once(b, [h1, h2, h3, h4])),
      900,
    ),
    await both([h1, h2, h3, h4]),
  );
  const s5 = await signOn(b, h5);
  record(
    "B: signs a file on v1.7",
    s5.stage === "done",
    JSON.stringify(s5).slice(0, 200),
  );
  record(
    "A lists it once",
    await until(async () => once(a, [h1, h2, h3, h4, h5]), 900),
    await both([h1, h2, h3, h4, h5]),
  );
  const held5 = await steady([h1, h2, h3, h4, h5], 180);
  record(
    "and every signature stays listed once on both (3 min)",
    held5.ok,
    held5.detail,
  );
}

// ── Restart leg (--phase=restart) ────────────────────────────────────────
// Two synced devices; one is locked and unlocked (its conductor stops and
// starts, as after an update), then the other writes a record: how long
// until the restarted device holds it, and the other way round. Every
// conductor start has a new network address, and the old one stays in the
// other device's list for a while. VAULT_MATRIX_RESTART_ROUNDS (5).
async function restartLeg() {
  console.log(
    "\n── Restart leg (a synced device restarts, then a record crosses, timed)",
  );
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b) {
    record(
      "restart leg skipped - set VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT to two FRESH test instances",
      true,
    );
    return;
  }
  const ROUNDS = Number(process.env.VAULT_MATRIX_RESTART_ROUNDS || 5);
  const LIMIT = Number(process.env.VAULT_MATRIX_RESTART_LIMIT || 600);
  const op = async (port, body) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body })).data ||
    {};
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const timeTo = async (fn, secs, since) => {
    const deadline = since + secs * 1000;
    while (Date.now() < deadline) {
      if (await fn().catch(() => false))
        return Math.round((Date.now() - since) / 100) / 10;
      await sleep(1000);
    }
    return null;
  };
  const until = async (fn, secs) =>
    (await timeTo(fn, secs, Date.now())) !== null;
  const has = async (port, text) =>
    ((await op(port, { op: "notes" })).notes || []).some(
      (n) => n.text === text,
    );
  const setupOf = async (port) =>
    (await vaultFetch(port, "/dev/status")).data?.setup || {};
  const password = `Matrix-restart-${randomHash().slice(0, 10)}!`;

  const created = await vaultFetch(a, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password,
      email: `matrix-restart-${Date.now()}@example.com`,
      display_name: "Matrix Restart",
    },
  });
  record(
    "A: identity created",
    created.status === 200 && !!created.data?.phrase,
    `${created.status} ${created.data?.description || ""}`,
  );
  if (created.status !== 200) return;
  record(
    "A: its records answer",
    await until(
      async () => Array.isArray((await op(a, { op: "list" })).devices),
      240,
    ),
  );
  await op(a, { op: "write", text: "restart: before B" });
  await op(a, { op: "round" });
  const restored = await vaultFetch(b, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password,
      phrase: created.data.phrase,
      restore: true,
    },
  });
  record(
    "B: restores the identity from the phrase",
    restored.status === 200 && restored.data?.restored === true,
    `${restored.status} ${restored.data?.description || ""}`,
  );
  record(
    "B: A's record arrives and its setup closes",
    await until(
      async () =>
        (await has(b, "restart: before B")) &&
        (await setupOf(b)).pending === false,
      600,
    ),
  );
  // Both directions work before any restart: the base to compare with.
  const base = Date.now();
  await op(a, { op: "write", text: "restart: base A to B" });
  const baseAB = await timeTo(
    () => has(b, "restart: base A to B"),
    LIMIT,
    base,
  );
  const base2 = Date.now();
  await op(b, { op: "write", text: "restart: base B to A" });
  const baseBA = await timeTo(
    () => has(a, "restart: base B to A"),
    LIMIT,
    base2,
  );
  console.log(
    `   no restart: A to B ${baseAB ?? "never"} s, B to A ${baseBA ?? "never"} s`,
  );
  record(
    "before any restart a record crosses each way",
    baseAB !== null && baseBA !== null,
    `A to B ${baseAB} s, B to A ${baseBA} s`,
  );

  const times = [];
  for (let round = 1; round <= ROUNDS; round++) {
    // B stops everything and starts again, as a restart for an update does.
    const locked = await vaultFetch(b, "/dev/lock", {
      method: "POST",
      body: {},
    });
    await sleep(3000);
    const t0 = Date.now();
    const unlocked = await vaultFetch(b, "/dev/unlock", {
      method: "POST",
      body: {},
    });
    if (locked.status !== 200 || unlocked.status !== 200) {
      record(
        `round ${round}: B restarts`,
        false,
        `${locked.status} ${unlocked.status}`,
      );
      break;
    }
    const ready = await timeTo(
      async () => (await op(b, { op: "status" })).conductor?.status === "ready",
      300,
      t0,
    );
    // A record written on A the moment B's conductor is ready again.
    const tA = Date.now();
    await op(a, { op: "write", text: `restart ${round}: A to B` });
    const toB = await timeTo(
      () => has(b, `restart ${round}: A to B`),
      LIMIT,
      tA,
    );
    // And one written on B.
    const tB = Date.now();
    await op(b, { op: "write", text: `restart ${round}: B to A` });
    const toA = await timeTo(
      () => has(a, `restart ${round}: B to A`),
      LIMIT,
      tB,
    );
    times.push({ round, ready, toB, toA });
    console.log(
      `   round ${round}: conductor ready ${ready ?? "never"} s after the restart; then A to B ${toB ?? "never"} s, B to A ${toA ?? "never"} s`,
    );
    record(
      `round ${round}: after the restart a record crosses each way within ${LIMIT} s`,
      toB !== null && toA !== null,
      `ready ${ready} s, A to B ${toB} s, B to A ${toA} s`,
    );
  }
  const sorted = (k) =>
    times
      .map((t) => t[k])
      .filter((v) => v !== null)
      .sort((x, y) => x - y);
  const [ab, ba] = [sorted("toB"), sorted("toA")];
  if (ab.length)
    console.log(
      `   A to B after a restart: fastest ${ab[0]} s, median ${ab[Math.floor(ab.length / 2)]} s, slowest ${ab[ab.length - 1]} s; B to A: fastest ${ba[0] ?? "-"} s, median ${ba[Math.floor(ba.length / 2)] ?? "-"} s, slowest ${ba[ba.length - 1] ?? "-"} s`,
    );
  console.log(`   TIMES ${JSON.stringify({ baseAB, baseBA, times })}`);
}

// ── Re-add leg (--phase=readd) ───────────────────────────────────────────
// A device removed and added back by the recovery phrase, ten times, each
// timed: from the phrase to the first record, to every record, and to its
// setup closing. It passes when every round recovers: the records all come
// back, setup closes by itself, inside VAULT_MATRIX_READD_LIMIT seconds
// (600). It also counts the rounds inside the mark we are working toward,
// VAULT_MATRIX_READD_MARK (120 s for every record): on 2026-11-19 four
// runs of ten had 4, 9, 4 and 7 rounds inside it. Setting
// VAULT_MATRIX_READD_STRICT=1 makes a round over the mark a failure.
// VAULT_MATRIX_READD_ROUNDS (10).
async function readdLeg() {
  console.log(
    "\n── Re-add leg (a device removed and added back by the phrase, timed)",
  );
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  if (!a || !b) {
    record(
      "re-add leg skipped - set VAULT_MATRIX_PORT and VAULT_MATRIX_RESTORE_PORT to two FRESH test instances",
      true,
    );
    return;
  }
  const ROUNDS = Number(process.env.VAULT_MATRIX_READD_ROUNDS || 10);
  const MARK = Number(process.env.VAULT_MATRIX_READD_MARK || 120);
  const LIMIT = Number(process.env.VAULT_MATRIX_READD_LIMIT || 600);
  const STRICT = process.env.VAULT_MATRIX_READD_STRICT === "1";
  const NOTES = 12;
  const op = async (port, body) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body })).data ||
    {};
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  // Seconds until `fn` is true, or null when `secs` ran out.
  const timeTo = async (fn, secs, since) => {
    const deadline = since + secs * 1000;
    while (Date.now() < deadline) {
      if (await fn().catch(() => false))
        return Math.round((Date.now() - since) / 100) / 10;
      await sleep(1000);
    }
    return null;
  };
  const until = async (fn, secs) =>
    (await timeTo(fn, secs, Date.now())) !== null;
  const setupOf = async (port) =>
    (await vaultFetch(port, "/dev/status")).data?.setup || {};
  const notesOn = async (port) =>
    ((await op(port, { op: "notes" })).notes || []).filter((n) =>
      /^readd note /.test(n.text || ""),
    ).length;
  const pwA = `Matrix-readd-a-${randomHash().slice(0, 10)}!`;
  const pwB = `Matrix-readd-b-${randomHash().slice(0, 10)}!`;

  const created = await vaultFetch(a, "/dev/setup-identity", {
    method: "POST",
    body: {
      api_url: API,
      password: pwA,
      email: `matrix-readd-${Date.now()}@example.com`,
      display_name: "Matrix Readd",
    },
  });
  record(
    "A: identity created",
    created.status === 200 && !!created.data?.phrase,
    `${created.status} ${created.data?.description || ""}`,
  );
  if (created.status !== 200) return;
  const phrase = created.data.phrase;
  record(
    "A: its records answer",
    await until(
      async () => Array.isArray((await op(a, { op: "list" })).devices),
      240,
    ),
  );
  for (let i = 0; i < NOTES; i++)
    await op(a, { op: "write", text: `readd note ${i}` });
  record(
    `A: holds its ${NOTES} records`,
    (await notesOn(a)) === NOTES,
    `${await notesOn(a)}`,
  );
  await op(a, { op: "round" });

  const times = [];
  for (let round = 1; round <= ROUNDS; round++) {
    if (round > 1) {
      // Remove B on A, then clear B's copy (it need not hear of the removal first).
      const installB = (await op(b, { op: "status" })).install_id;
      const removed = await op(a, { op: "remove", install_id: installB });
      if (removed.removed !== true) {
        record(`round ${round}: A removes B`, false, JSON.stringify(removed));
        break;
      }
      await op(a, { op: "round" });
    }
    if (
      round > 1 ||
      (await vaultFetch(b, "/status")).data?.initialized !== false
    ) {
      const reset = await vaultFetch(b, "/dev/reset", { method: "POST" });
      if (reset.status !== 200) {
        record(`round ${round}: B's copy is removed`, false, `${reset.status}`);
        break;
      }
    }
    const t0 = Date.now();
    const door = await vaultFetch(b, "/dev/devices", {
      method: "POST",
      body: { op: "phrase-door", phrase, password: pwB },
    });
    if (door.status !== 200) {
      record(
        `round ${round}: the phrase adds B`,
        false,
        `${door.status} ${JSON.stringify(door.data).slice(0, 160)}`,
      );
      break;
    }
    const first = await timeTo(async () => (await notesOn(b)) > 0, 900, t0);
    const all =
      first === null
        ? null
        : await timeTo(async () => (await notesOn(b)) === NOTES, 900, t0);
    const closed =
      all === null
        ? null
        : await timeTo(
            async () => (await setupOf(b)).pending === false,
            900,
            t0,
          );
    times.push({ round, first, all, closed });
    console.log(
      `   round ${round}: first record ${first ?? "never"} s, every record ${all ?? "never"} s, setup closed ${closed ?? "never"} s`,
    );
    const within = STRICT ? MARK : LIMIT;
    record(
      `round ${round}: every record is back and setup closed within ${within} s of the phrase`,
      all !== null &&
        closed !== null &&
        all <= within &&
        (STRICT || closed <= LIMIT),
      `first ${first} s, all ${all} s, setup closed ${closed} s`,
    );
    // A sees B back before the next removal.
    await until(async () => {
      await op(a, { op: "round" });
      const id = (await op(b, { op: "status" })).install_id;
      return ((await op(a, { op: "list" })).devices || []).some(
        (d) => d.install_id === id && d.state !== "removed",
      );
    }, 180);
  }
  const done = times
    .filter((t) => t.all !== null)
    .map((t) => t.all)
    .sort((x, y) => x - y);
  const closes = times
    .filter((t) => t.closed !== null)
    .map((t) => t.closed)
    .sort((x, y) => x - y);
  record(
    `all ${ROUNDS} rounds ran`,
    times.length === ROUNDS,
    `${times.length}`,
  );
  record(
    "in every round the setup closed by itself",
    closes.length === times.length && times.length > 0,
    `${closes.length} of ${times.length}`,
  );
  console.log(
    `   inside the ${MARK} s mark: ${done.filter((t) => t <= MARK).length} of ${ROUNDS} rounds`,
  );
  if (done.length)
    console.log(
      `   every record: fastest ${done[0]} s, median ${done[Math.floor(done.length / 2)]} s, slowest ${done[done.length - 1]} s; setup closed: fastest ${closes[0] ?? "-"} s, slowest ${closes[closes.length - 1] ?? "-"} s`,
    );
  console.log(`   TIMES ${JSON.stringify(times)}`);
}

// ── Moved-while-off leg (--phase=moved-off-before | -during | -after) ────
// One identity on two devices. A was made the earlier way, on its identity's
// key; B joined from the phrase. Each holds copies of the other's app backups.
// before: both on, records and backup copies cross both ways. The script
//   then stops B.
// during: with B off, A is given a key of its own, then writes a record and
//   makes a backup. It still opens the copy it holds of B's backup.
// after:  B is started again. It reads what A wrote under its new key, gets
//   and opens A's new backup, and what B writes and backs up reaches A.
//   Neither lists the other twice.
async function movedOffLeg(phase) {
  console.log(`\n── Moved-while-off leg (${phase})`);
  const fs = await import("node:fs");
  const stateFile = process.env.VAULT_MATRIX_STATE;
  if (!stateFile) {
    record(
      "moved-off leg skipped - run it through scripts/matrix-moved-off.sh",
      true,
    );
    return;
  }
  const op = async (port, body) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body })).data ||
    {};
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const short = (v) => JSON.stringify(v ?? null).slice(0, 260);
  const until = async (fn, secs) => {
    const deadline = Date.now() + secs * 1000;
    while (Date.now() < deadline) {
      if (await fn().catch(() => false)) return true;
      await sleep(3000);
    }
    return false;
  };
  const setupOf = async (port) =>
    (await vaultFetch(port, "/dev/status")).data?.setup || {};
  const APP = "matrix_app";
  // The copies `port` holds of the backups `install` made, among `labels`,
  // that open as what was put in them.
  const copies = async (port, install, labels, who) =>
    ((await op(port, { op: "backups", client_id: APP })).held || []).filter(
      (h) =>
        h.from === install &&
        labels.includes(h.label) &&
        h.opens_as === `${who} backup ${h.label}`,
    ).length;
  const notesOn = async (port) =>
    ((await op(port, { op: "notes" })).notes || []).map((n) => n.text);
  const others = async (port, mine) =>
    ((await op(port, { op: "list" })).devices || []).filter(
      (d) => d.install_id !== mine && d.state !== "removed",
    );
  const EARLY = ["one", "two", "three"];

  if (phase === "moved-off-before") {
    const a = Number(process.env.VAULT_MATRIX_PORT || 0);
    const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
    const password = `Matrix-moff-${randomHash().slice(0, 10)}!`;
    const created = await vaultFetch(a, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password,
        email: `matrix-moved-off-${Date.now()}@example.com`,
        display_name: "Matrix Moved Off",
      },
    });
    record(
      "A: identity created",
      created.status === 200 && !!created.data?.phrase,
      `${created.status} ${created.data?.description || ""}`,
    );
    if (created.status !== 200) return;
    record(
      "A: its records answer",
      await until(
        async () => Array.isArray((await op(a, { op: "list" })).devices),
        240,
      ),
    );
    const stA = await op(a, { op: "status" });
    record(
      "A was made the earlier way: it runs as its identity's key",
      stA.own_conductor_key === false,
      short(stA),
    );
    await op(a, { op: "write", text: "from A, before" });
    await op(a, { op: "connect", client_id: APP, app_name: "Matrix App" });
    for (const label of EARLY)
      await op(a, {
        op: "backup",
        client_id: APP,
        label,
        text: `A backup ${label}`,
      });
    record(
      "A: a round says what it holds",
      (await op(a, { op: "round" })).round === "done",
    );
    const installA = stA.install_id;
    const restored = await vaultFetch(b, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password,
        phrase: created.data.phrase,
        restore: true,
      },
    });
    record(
      "B: restores the identity from the phrase",
      restored.status === 200 && restored.data?.restored === true,
      `${restored.status} ${restored.data?.description || ""}`,
    );
    if (restored.status !== 200) return;
    record(
      "B: A's record arrives",
      await until(
        async () => (await notesOn(b)).includes("from A, before"),
        600,
      ),
    );
    record(
      `B: holds and opens a copy of each of A's ${EARLY.length} backups`,
      await until(
        async () => (await copies(b, installA, EARLY, "A")) === EARLY.length,
        600,
      ),
      `${await copies(b, installA, EARLY, "A")} of ${EARLY.length}`,
    );
    record(
      "B: its setup closes beside A",
      await until(async () => (await setupOf(b)).pending === false, 600),
      short(await setupOf(b)),
    );
    const installB = (await op(b, { op: "status" })).install_id;
    await op(b, { op: "connect", client_id: APP, app_name: "Matrix App" });
    await op(b, {
      op: "backup",
      client_id: APP,
      label: "bone",
      text: "B backup bone",
    });
    await op(b, { op: "round" });
    record(
      "A: holds and opens a copy of B's backup",
      await until(
        async () => (await copies(a, installB, ["bone"], "B")) === 1,
        720,
      ),
    );
    fs.writeFileSync(
      stateFile,
      JSON.stringify({ password, installA, installB }),
      { mode: 0o600 },
    );
    return;
  }

  const { password, installA, installB } = JSON.parse(
    fs.readFileSync(stateFile, "utf8"),
  );

  if (phase === "moved-off-during") {
    // B is stopped. A alone.
    const a = Number(process.env.VAULT_MATRIX_PORT || 0);
    let own;
    for (let i = 0; ; i++) {
      own = await op(a, { op: "own-key" });
      if (
        i >= 15 ||
        !/not_ready|already_running/.test(String(own.failed ?? ""))
      )
        break;
      await sleep(20_000);
    }
    record(
      "A is given a key of its own while B is off",
      typeof own.carried === "number",
      short(own),
    );
    if (typeof own.carried !== "number") return;
    record(
      "A: conductor and cells ready under the new key",
      (await waitConductorReady(a, 300)) && (await waitCellsReady(a, 300)) >= 0,
    );
    const stA = await op(a, { op: "status" });
    record(
      "A runs as a key of its own, as the same install",
      stA.own_conductor_key === true && stA.install_id === installA,
      short(stA),
    );
    // CARRY_FAILS=<n>: the carry of A's records is stopped partway n times
    // (after its first record each time). The copy A holds for B, which is
    // off and has no other holder, is there at every look, and the carry
    // ends once it is left alone.
    const fails = Number(process.env.VAULT_MATRIX_CARRY_FAILS || 0);
    if (fails) {
      let [stopped, fewest, looks] = [0, 1, 0];
      const t0 = Date.now();
      let owed = true;
      // The carry is tried again by the Vault's own rounds. A round asked
      // for here also asks B, which is off, and that takes about a minute:
      // waited for, it would leave one look, after the carry ended.
      op(a, { op: "round" }).catch(() => {});
      while (owed && Date.now() - t0 < 900_000) {
        const st = await op(a, { op: "status" });
        const held = await copies(a, installB, ["bone"], "B");
        stopped = Math.max(stopped, st.carry_stopped_by_run ?? 0);
        fewest = Math.min(fewest, held);
        looks++;
        owed = st.carry_owed !== false;
        if (owed) await sleep(2000);
      }
      record(
        `the carry was stopped partway ${fails} times, and then ended`,
        stopped === fails && !owed,
        `stopped ${stopped}, still owed ${owed}, ${Math.round((Date.now() - t0) / 1000)} s`,
      );
      record(
        "at every look while it was half done, A held and opened the copy of B's backup",
        fewest === 1 && looks > fails,
        `${looks} looks, fewest ${fewest}`,
      );
    }
    record(
      "A: reads its own earlier record under the new key",
      await until(
        async () => (await notesOn(a)).includes("from A, before"),
        600,
      ),
      short(await notesOn(a)),
    );
    record(
      "A: still holds and opens the copy of B's backup",
      await until(
        async () => (await copies(a, installB, ["bone"], "B")) === 1,
        300,
      ),
    );
    await op(a, { op: "write", text: "from A, after the move" });
    const backed = await op(a, {
      op: "backup",
      client_id: APP,
      label: "after",
      text: "A backup after",
    });
    record(
      "A: an app backs up through it as before",
      backed.saved === "after",
      short(backed),
    );
    await op(a, { op: "round" });
    return;
  }

  // after: B has been started again on its own folder.
  const a = Number(process.env.VAULT_MATRIX_PORT || 0);
  const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  fs.rmSync(stateFile, { force: true });
  const t0 = Date.now();
  const took = () => `${Math.round((Date.now() - t0) / 1000)} s`;
  const unlocked = await vaultFetch(b, "/dev/unlock-with-password", {
    method: "POST",
    body: { password },
  });
  record(
    "B: started again and unlocked",
    unlocked.status === 200,
    `${unlocked.status} ${short(unlocked.data)}`,
  );
  if (unlocked.status !== 200) return;
  record(
    "B: conductor and cells ready",
    (await waitConductorReady(b, 300)) && (await waitCellsReady(b, 300)) >= 0,
  );
  record(
    "B: reads what A wrote under its new key",
    await until(
      async () => (await notesOn(b)).includes("from A, after the move"),
      900,
    ),
    `${took()} ${short(await notesOn(b))}`,
  );
  record(
    "B: gets and opens the backup A made after the move",
    await until(
      async () => (await copies(b, installA, ["after"], "A")) === 1,
      900,
    ),
    took(),
  );
  record(
    `B: still opens the ${EARLY.length} backups A made before it`,
    (await copies(b, installA, EARLY, "A")) === EARLY.length,
    `${await copies(b, installA, EARLY, "A")} of ${EARLY.length}`,
  );
  await op(b, { op: "write", text: "from B, back" });
  await op(b, {
    op: "backup",
    client_id: APP,
    label: "btwo",
    text: "B backup btwo",
  });
  await op(b, { op: "round" });
  record(
    "A: reads what B wrote after coming back",
    await until(async () => (await notesOn(a)).includes("from B, back"), 900),
    `${took()} ${short(await notesOn(a))}`,
  );
  record(
    "A: gets and opens the backup B made after coming back",
    await until(
      async () => (await copies(a, installB, ["btwo"], "B")) === 1,
      900,
    ),
    took(),
  );
  const [onA, onB] = [await others(a, installA), await others(b, installB)];
  record(
    "each lists the other once, not removed",
    onA.length === 1 &&
      onA[0].install_id === installB &&
      onB.length === 1 &&
      onB[0].install_id === installA,
    `${short(onA.map((d) => d.install_id))} ${short(onB.map((d) => d.install_id))}`,
  );
}

// ── Maker-off leg (--phase=maker-off-before | maker-off-after) ──────────
// 11-19, a person's Mac: a device joins while one sibling is on and the
// device that MADE the app backups is off. The new device asked the one that
// was off for each backup in turn (20 s a copy); behind that step its round
// told nobody it was there and could not close its setup, and it never got
// those backups though the sibling that was on held a copy of each.
// before: A creates the identity and makes backups, B restores and holds a
//   copy of each. The script then stops A.
// after:  C restores beside B alone. It gets A's backups from B, its setup
//   closes, B hears it as set up, and no round of C's runs long.
async function makerOffLeg(phase) {
  console.log(`\n── Maker-off leg (${phase})`);
  const fs = await import("node:fs");
  const stateFile = process.env.VAULT_MATRIX_STATE;
  if (!stateFile) {
    record(
      "maker-off leg skipped - run it through scripts/matrix-maker-off.sh",
      true,
    );
    return;
  }
  const op = async (port, body) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body })).data ||
    {};
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (fn, secs) => {
    const deadline = Date.now() + secs * 1000;
    while (Date.now() < deadline) {
      if (await fn().catch(() => false)) return true;
      await sleep(3000);
    }
    return false;
  };
  const setupOf = async (port) =>
    (await vaultFetch(port, "/dev/status")).data?.setup || {};
  const LABELS = ["one", "two", "three", "four", "five", "six"];
  const copiesFrom = async (port, install) =>
    (
      (await op(port, { op: "backups", client_id: "matrix_app" })).held || []
    ).filter(
      (h) =>
        h.from === install &&
        LABELS.includes(h.label) &&
        h.opens_as === `A backup ${h.label}`,
    ).length;

  if (phase === "maker-off-before") {
    const a = Number(process.env.VAULT_MATRIX_PORT || 0);
    const b = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
    const password = `Matrix-off-${randomHash().slice(0, 10)}!`;
    const created = await vaultFetch(a, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password,
        email: `matrix-maker-off-${Date.now()}@example.com`,
        display_name: "Matrix Maker Off",
      },
    });
    record(
      "A: identity created",
      created.status === 200 && !!created.data?.phrase,
      `${created.status} ${created.data?.description || ""}`,
    );
    if (created.status !== 200) return;
    record(
      "A: its records answer",
      await until(
        async () => Array.isArray((await op(a, { op: "list" })).devices),
        240,
      ),
    );
    await op(a, { op: "write", text: "from A, the maker" });
    await op(a, {
      op: "connect",
      client_id: "matrix_app",
      app_name: "Matrix App",
    });
    for (const label of LABELS)
      await op(a, {
        op: "backup",
        client_id: "matrix_app",
        label,
        text: `A backup ${label}`,
      });
    record(
      "A: a round says what it holds",
      (await op(a, { op: "round" })).round === "done",
    );
    const installA = (await op(a, { op: "status" })).install_id;
    const restored = await vaultFetch(b, "/dev/setup-identity", {
      method: "POST",
      body: {
        api_url: API,
        password,
        phrase: created.data.phrase,
        restore: true,
      },
    });
    record(
      "B: restores the identity from the phrase",
      restored.status === 200 && restored.data?.restored === true,
      `${restored.status} ${restored.data?.description || ""}`,
    );
    record(
      "B: A's record arrives",
      await until(
        async () =>
          ((await op(b, { op: "notes" })).notes || []).some(
            (n) => n.text === "from A, the maker",
          ),
        600,
      ),
    );
    record(
      `B: holds and opens a copy of each of A's ${LABELS.length} backups`,
      await until(
        async () => (await copiesFrom(b, installA)) === LABELS.length,
        600,
      ),
      `${await copiesFrom(b, installA)} of ${LABELS.length}`,
    );
    record(
      "B: its setup closes beside A",
      await until(async () => (await setupOf(b)).pending === false, 600),
      JSON.stringify(await setupOf(b)),
    );
    const installB = (await op(b, { op: "status" })).install_id;
    fs.writeFileSync(
      stateFile,
      JSON.stringify({
        phrase: created.data.phrase,
        password,
        installA,
        installB,
      }),
      { mode: 0o600 },
    );
    return;
  }

  // after: A is stopped. B is on; C is fresh.
  const b = Number(process.env.VAULT_MATRIX_PORT || 0);
  const c = Number(process.env.VAULT_MATRIX_RESTORE_PORT || 0);
  const { phrase, password, installA } = JSON.parse(
    fs.readFileSync(stateFile, "utf8"),
  );
  fs.rmSync(stateFile, { force: true });
  const t0 = Date.now();
  const took = () => `${Math.round((Date.now() - t0) / 1000)} s`;
  const restored = await vaultFetch(c, "/dev/setup-identity", {
    method: "POST",
    body: { api_url: API, password, phrase, restore: true },
  });
  record(
    "C: restores the identity from the phrase, the maker of the backups off",
    restored.status === 200 && restored.data?.restored === true,
    `${restored.status} ${restored.data?.description || ""}`,
  );
  if (restored.status !== 200) return;
  record(
    "C: being set up from the moment it joins",
    (await setupOf(c)).pending === true,
    JSON.stringify(await setupOf(c)),
  );
  record(
    "C: the records arrive from B",
    await until(
      async () =>
        ((await op(c, { op: "notes" })).notes || []).some(
          (n) => n.text === "from A, the maker",
        ),
      600,
    ),
    took(),
  );
  const installC = (await op(c, { op: "status" })).install_id;
  // The three things that did not happen on 11-19.
  record(
    "C: its setup closes with the maker off (it kept the notice up for good)",
    await until(async () => (await setupOf(c)).pending === false, 720),
    `${took()} ${JSON.stringify(await setupOf(c))}`,
  );
  const seenByB = async () =>
    ((await op(b, { op: "list" })).devices || []).find(
      (d) => d.install_id === installC,
    );
  record(
    'B: hears C and shows it as set up (it showed "Heard 20 min ago, Receiving")',
    await until(async () => {
      const d = await seenByB();
      return (
        !!d &&
        d.state !== "setting_up" &&
        typeof d.heard_at === "number" &&
        Date.now() - d.heard_at < 5 * 60_000
      );
    }, 420),
    `${took()} ${JSON.stringify(await seenByB()).slice(0, 220)}`,
  );
  record(
    `C: gets each of A's ${LABELS.length} backups from B, which holds copies (it never got them)`,
    await until(
      async () => (await copiesFrom(c, installA)) === LABELS.length,
      720,
    ),
    `${took()} ${await copiesFrom(c, installA)} of ${LABELS.length}`,
  );
  // No round of C's ran long behind a device that was off (the log names
  // every round over 30 s and what it spent the time on).
  const logDir = process.env.VAULT_MATRIX_C_DIR || "";
  const logs = [
    "xdg/com.flowsta.vault.staging/logs/Flowsta Vault (Staging).log",
    "xdg/com.flowsta.vault/logs/Flowsta Vault.log",
  ]
    .map((f) => `${logDir}/${f}`)
    .filter((f) => fs.existsSync(f));
  const lines = logs.length ? fs.readFileSync(logs[0], "utf8").split("\n") : [];
  const slow = lines
    .filter((l) => /a slow (full|light) round \((\d+)s\)/.test(l))
    .map((l) => ({
      secs: Number(/round \((\d+)s\)/.exec(l)[1]),
      line: l.slice(l.indexOf("[devices]")),
    }));
  const longest = slow.reduce((m, x) => Math.max(m, x.secs), 0);
  record(
    "C: its log is there to read",
    lines.length > 0,
    logs[0] || `none under ${logDir}`,
  );
  record(
    "C: no round ran over two minutes (one ran for half an hour)",
    lines.length > 0 && longest <= 120,
    slow.length
      ? slow
          .map((x) => x.line)
          .join(" | ")
          .slice(0, 300)
      : "no round over 30 s",
  );
  const asked = lines.filter((l) =>
    /not fetched this time: the other device has not been heard/.test(l),
  ).length;
  console.log(
    `   C asked the device that was off ${asked} time(s) in ${took()}; its longest round ${longest || "under 30"} s`,
  );
}

// ── Hardening leg (--phase=hardening) ──────────────────────────────────
//
// Who may learn or do what through the local API, on ONE unlocked test
// instance with an identity (VAULT_MATRIX_PORT): where a request is
// addressed, a page with no Origin, the identity check's answer per caller,
// per-origin instance ids, apps that share an origin, the link token, and
// an app unlinking only its own link. Links are made with the harness
// (`/dev/devices` connect), so no dialog is needed.
async function hardeningLeg() {
  const http = await import("node:http");
  const port = Number(process.env.VAULT_MATRIX_PORT || 0);
  if (!port) throw new Error("--phase=hardening needs VAULT_MATRIX_PORT");
  // A request with exactly the headers written here (fetch will not set Host).
  const raw = (path, { method = "GET", headers = {}, body } = {}) =>
    new Promise((done, fail) => {
      const payload = body === undefined ? undefined : JSON.stringify(body);
      const req = http.request(
        {
          host: "127.0.0.1",
          port,
          path,
          method,
          headers: {
            ...(payload
              ? {
                  "content-type": "application/json",
                  "content-length": Buffer.byteLength(payload),
                }
              : {}),
            ...headers,
          },
        },
        (res) => {
          let text = "";
          res.on("data", (c) => (text += c));
          res.on("end", () => {
            let data = null;
            try {
              data = JSON.parse(text);
            } catch {}
            done({ status: res.statusCode, data, headers: res.headers });
          });
        },
      );
      req.on("error", fail);
      if (payload) req.write(payload);
      req.end();
    });
  const here = { Host: `127.0.0.1:${port}` };
  const from = (origin, extra = {}) => ({
    ...here,
    ...(origin ? { Origin: origin } : {}),
    ...extra,
  });
  const op = async (body) =>
    (await vaultFetch(port, "/dev/devices", { method: "POST", body })).data ||
    {};
  const until = async (fn, secs) => {
    const deadline = Date.now() + secs * 1000;
    while (Date.now() < deadline) {
      if (await fn().catch(() => false)) return true;
      await sleep(2000);
    }
    return false;
  };

  const local = await raw("/status", { headers: here });
  const me = local.data?.agent_pub_key;
  record(
    "hardening: the test Vault is unlocked with an identity",
    local.status === 200 && !!me,
    JSON.stringify(local.data).slice(0, 160),
  );
  if (!me) return;
  const other = fakeAgentKey();
  const STRANGER = "https://stranger.example";

  // 1. Where the request is addressed.
  for (const host of [
    `example.org:${port}`,
    `127.0.0.1.example.org:${port}`,
    `192.168.1.20:${port}`,
  ]) {
    const r = await raw("/status", { headers: { Host: host } });
    record(
      `a request addressed to ${host} is refused`,
      r.status === 403 && r.data?.error === "not_addressed_here",
      `${r.status} ${JSON.stringify(r.data)}`,
    );
  }
  record(
    "localhost is this computer too",
    (await raw("/status", { headers: { Host: `localhost:${port}` } }))
      .status === 200,
  );

  // 2. A browser request with no Origin is a page, not a local program.
  const page = await raw("/status", {
    headers: {
      ...here,
      "Sec-Fetch-Site": "cross-site",
      "Sec-Fetch-Mode": "no-cors",
    },
  });
  record(
    "a page with no Origin is not shown the identity",
    page.status === 200 &&
      !page.data?.agent_pub_key &&
      !page.data?.active_identity &&
      !page.headers["x-flowsta-vault-identity"],
    JSON.stringify(page.data).slice(0, 160),
  );
  const pagePost = await raw("/show", {
    method: "POST",
    headers: { ...here, "Sec-Fetch-Site": "cross-site" },
    body: {},
  });
  record(
    "a page with no Origin cannot post",
    pagePost.status === 403 && pagePost.data?.error === "origin_required",
    `${pagePost.status} ${JSON.stringify(pagePost.data)}`,
  );

  // A link is found again by its origin: one asked for with none is refused before any dialog.
  const noOriginLink = await raw("/link-identity", {
    method: "POST",
    headers: here,
    body: {
      app_name: "No origin",
      client_id: process.env.VAULT_MATRIX_APP_CLIENT_ID || "flowsta_app_test",
      app_agent_pub_key: fakeAgentKey(),
    },
  });
  record(
    "a link request with no origin is refused",
    noOriginLink.status === 403 &&
      noOriginLink.data?.error === "origin_required" &&
      /Origin header/.test(noOriginLink.data?.description || ""),
    `${noOriginLink.status} ${JSON.stringify(noOriginLink.data)}`,
  );

  // 3. The identity, its header and the instance id, per caller.
  record(
    "a local program sees the identity and its header",
    local.headers["x-flowsta-vault-identity"] === me,
  );
  const stranger = await raw("/status", { headers: from(STRANGER) });
  record(
    "a site the person never approved sees neither",
    stranger.status === 200 &&
      !stranger.data?.agent_pub_key &&
      !stranger.headers["x-flowsta-vault-identity"],
  );
  const idA = stranger.data?.instance_id;
  const idA2 = (await raw("/status", { headers: from(STRANGER) })).data
    ?.instance_id;
  const idB = (
    await raw("/status", { headers: from("https://another.example") })
  ).data?.instance_id;
  record(
    "each origin gets its own instance id, steady for that origin",
    !!idA &&
      idA === idA2 &&
      idA !== idB &&
      idA !== local.data?.instance_id &&
      idB !== local.data?.instance_id,
    `${idA} ${idB} ${local.data?.instance_id}`,
  );
  const portFile =
    (await vaultFetch(port, "/dev/status").catch(() => null))?.data || {};
  record(
    "a local program gets the id the second launch looks for",
    /^[0-9a-f]{16}$/.test(local.data?.instance_id || ""),
    JSON.stringify(portFile.instance_id ?? local.data?.instance_id),
  );
  await vaultFetch(port, "/dev/claim", {
    method: "POST",
    body: { url: `flowsta://claim/v1?nonce=${"ab".repeat(16)}` },
  });
  const claimsStranger = (await raw("/status", { headers: from(STRANGER) }))
    .data?.claims;
  const claimsFlowsta = (await raw("/status", { headers: from(ORIGIN) })).data
    ?.claims;
  record(
    "the sign-in nonces go to Flowsta sites and local programs only",
    Array.isArray(claimsStranger) &&
      claimsStranger.length === 0 &&
      (claimsFlowsta || []).includes("ab".repeat(16)),
    `${JSON.stringify(claimsStranger)} ${JSON.stringify(claimsFlowsta)}`,
  );

  // 4. The identity check answers at once only for an entitled caller.
  const q = (key) => `/status?expected_identity=${encodeURIComponent(key)}`;
  const right = await raw(q(me), { headers: from(STRANGER) });
  const wrong = await raw(q(other), { headers: from(STRANGER) });
  const strip = (d) => JSON.stringify({ ...d, instance_id: undefined });
  record(
    "a site with no history cannot tell a right guess from a wrong one",
    right.status === 200 &&
      wrong.status === 200 &&
      strip(right.data) === strip(wrong.data),
    `${right.status} ${wrong.status}`,
  );
  const pageGuess = await raw(q(other), {
    headers: { ...here, "Sec-Fetch-Site": "cross-site" },
  });
  record(
    "nor can a page with no Origin",
    pageGuess.status === 200,
    `${pageGuess.status}`,
  );
  record(
    "a Flowsta site is told at once",
    (await raw(q(other), { headers: from(ORIGIN) })).status === 409 &&
      (await raw(q(me), { headers: from(ORIGIN) })).status === 200,
  );
  record(
    "a local program is told at once",
    (await raw(q(other), { headers: here })).status === 409,
  );
  // Node's built-in fetch marks every request `sec-fetch-mode: cors` and
  // sends no Origin: a local program all the same, on a GET and on a POST.
  const nodeGuess = await fetch(`http://127.0.0.1:${port}${q(other)}`);
  const nodeStatus = await (await fetch(`http://127.0.0.1:${port}/status`))
    .json()
    .catch(() => ({}));
  const nodePost = await fetch(`http://127.0.0.1:${port}/backup/retrieve`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ client_id: "flowsta_app_" + "0".repeat(64) }),
  });
  const nodePostBody = await nodePost.json().catch(() => ({}));
  record(
    "a Node program's fetch is a local program's",
    nodeGuess.status === 409 &&
      !!nodeStatus.active_identity &&
      nodePostBody.error !== "origin_required",
    `${nodeGuess.status} ${JSON.stringify(nodeStatus).slice(0, 80)} ${nodePost.status} ${nodePostBody.error}`,
  );
  const LINKED = "https://linked-matrix.example";
  await op({
    op: "connect",
    client_id: "matrix_linked",
    app_name: "Matrix Linked",
    origin: LINKED,
    app_agent_pub_key: "matrix-linked-key",
  });
  const linkedWrong = await raw(q(other), { headers: from(LINKED) });
  record(
    "an app linked under this identity is told at once",
    linkedWrong.status === 409 &&
      linkedWrong.data?.error === "identity_mismatch" &&
      (await raw(q(me), { headers: from(LINKED) })).status === 200,
    `${linkedWrong.status}`,
  );
  const auth = (origin, key) =>
    raw("/authenticate", {
      method: "POST",
      headers: from(origin),
      body: {
        app_name: "Matrix",
        reason: "hardening",
        challenge: Buffer.from(
          `matrix-hardening:${crypto.randomBytes(8).toString("hex")}`,
          "utf8",
        ).toString("base64"),
        expected_identity: key,
      },
    });
  const deferred = await auth(STRANGER, other);
  record(
    "for a site with no history the check runs after consent, and still refuses",
    deferred.status === 409 && deferred.data?.error === "identity_mismatch",
    `${deferred.status} ${JSON.stringify(deferred.data).slice(0, 120)}`,
  );
  const deferredOk = await auth(STRANGER, me);
  record(
    "and passes for the right identity",
    deferredOk.status === 200 && !!deferredOk.data?.signature,
    `${deferredOk.status} ${JSON.stringify(deferredOk.data).slice(0, 120)}`,
  );

  // 5. /link-status answers for the caller's own link.
  const ls = (origin, key) =>
    raw(`/link-status?app_agent_pub_key=${encodeURIComponent(key)}`, {
      headers: from(origin),
    });
  record(
    "an app is told its own link",
    (await ls(LINKED, "matrix-linked-key")).data?.linked === true,
  );
  record(
    "another site asking about that key is told it is not linked",
    (await ls(STRANGER, "matrix-linked-key")).data?.linked === false,
  );
  record(
    "a local program may ask about any link",
    (await ls(null, "matrix-linked-key")).data?.linked === true,
  );

  // 6. Two apps on one origin: never "the first".
  const SHELL = "matrix-shell://localhost";
  await op({
    op: "connect",
    client_id: "matrix_first",
    app_name: "Matrix First",
    origin: SHELL,
    app_agent_pub_key: "matrix-first-key",
  });
  const alone = await raw("/app-secret", {
    method: "POST",
    headers: from(SHELL),
    body: { label: "network" },
  });
  record(
    "one app on an origin is that app, as before",
    alone.status === 200 && /^[0-9a-f]{64}$/.test(alone.data?.secret_hex || ""),
    `${alone.status}`,
  );
  await op({
    op: "connect",
    client_id: "matrix_second",
    app_name: "Matrix Second",
    origin: SHELL,
    app_agent_pub_key: "matrix-second-key",
  });
  const secret = (body) =>
    raw("/app-secret", {
      method: "POST",
      headers: from(SHELL),
      body: { label: "network", ...body },
    });
  const unnamed = await secret({});
  record(
    "two apps on one origin: a request that does not say which gets no app's secret",
    unnamed.status === 403 && unnamed.data?.error === "app_ambiguous",
    `${unnamed.status} ${JSON.stringify(unnamed.data)}`,
  );
  const s1 = await secret({ client_id: "matrix_first" });
  const s2 = await secret({ client_id: "matrix_second" });
  record(
    "each gets its own when it says which it is",
    s1.status === 200 &&
      s2.status === 200 &&
      s1.data?.secret_hex === alone.data?.secret_hex &&
      s2.data?.secret_hex !== s1.data?.secret_hex,
    `${s1.status} ${s2.status}`,
  );
  const list = await raw("/backup/list?client_id=matrix_second", {
    headers: from(SHELL),
  });
  const listUnnamed = await raw("/backup/list", { headers: from(SHELL) });
  record(
    "the same on a GET",
    list.status === 200 &&
      listUnnamed.status === 403 &&
      listUnnamed.data?.error === "app_ambiguous",
    `${list.status} ${listUnnamed.status}`,
  );
  const seesIdentity = await raw("/status", { headers: from(SHELL) });
  record(
    "both still see the identity they are linked under",
    seesIdentity.data?.agent_pub_key === me,
  );
  const wrote = await raw("/backup", {
    method: "POST",
    headers: from(SHELL),
    body: {
      client_id: "matrix_second",
      app_name: "Matrix Second",
      label: "hardening",
      data: { n: 2 },
    },
  });
  const readBack = await raw("/backup/retrieve", {
    method: "POST",
    headers: from(SHELL),
    body: { client_id: "matrix_second", label: "hardening" },
  });
  const firstReads = await raw("/backup/retrieve", {
    method: "POST",
    headers: from(SHELL),
    body: { client_id: "matrix_first", label: "hardening" },
  });
  record(
    "the second app writes and reads its own backup (it could not before), and it is not the first app's",
    wrote.status === 200 &&
      readBack.status === 200 &&
      firstReads.status === 404,
    `${wrote.status} ${readBack.status} ${firstReads.status}`,
  );

  // 7. The link token.
  const TOKEN_ORIGIN = "matrix-token://app";
  await op({
    op: "connect",
    client_id: "matrix_token",
    app_name: "Matrix Token",
    origin: TOKEN_ORIGIN,
    app_agent_pub_key: "matrix-token-key",
    give_link_token: "matrix-token-value",
    require_its_token: true,
    give_email_grant: true,
  });
  const tok = (body) =>
    raw("/app-secret", {
      method: "POST",
      headers: from(TOKEN_ORIGIN),
      body: { label: "network", ...body },
    });
  const none = await tok({});
  record(
    "a link that needs its token is not reachable without it",
    none.status === 403 && none.data?.error === "link_token_required",
    `${none.status} ${JSON.stringify(none.data)}`,
  );
  const good = await tok({ link_token: "matrix-token-value" });
  record(
    "with its token it is",
    good.status === 200 && !!good.data?.secret_hex,
    `${good.status}`,
  );
  const bad = await tok({ link_token: "not-the-token" });
  record(
    "a token no link holds is refused",
    bad.status === 403 && bad.data?.error === "invalid_link_token",
    `${bad.status} ${JSON.stringify(bad.data)}`,
  );
  const elsewhere = await raw("/app-secret", {
    method: "POST",
    headers: from(SHELL),
    body: { label: "network", link_token: "matrix-token-value" },
  });
  record(
    "a token is good only from the origin its link was made from",
    elsewhere.status === 403 && elsewhere.data?.error === "invalid_link_token",
    `${elsewhere.status}`,
  );
  const getTok = await raw("/backup/list?link_token=matrix-token-value", {
    headers: from(TOKEN_ORIGIN),
  });
  record(
    "a GET carries the token in the query",
    getTok.status === 200,
    `${getTok.status}`,
  );

  // 8. An app unlinks only its own link.
  const revoke = (origin, body) =>
    raw("/revoke-identity", {
      method: "POST",
      headers: from(origin),
      body: { app_name: "x", ...body },
    });
  const connections = async () =>
    (await op({ op: "connections" })).connections ||
    (await op({ op: "connections" }));
  const linkedNow = async (key) => (await ls(null, key)).data?.linked === true;
  const lastLine = async () => {
    const d = (await vaultFetch(port, "/dev/status")).data || {};
    return {
      kind: (d.activity || [])[0] || null,
      text: JSON.stringify(d.activity_last || null),
    };
  };
  const lineBefore = await lastLine();
  const byStranger = await revoke(STRANGER, {
    app_agent_pub_key: "matrix-first-key",
  });
  record(
    "another site cannot unlink an app",
    byStranger.data?.removed === false && (await linkedNow("matrix-first-key")),
    `${byStranger.status} ${JSON.stringify(byStranger.data)}`,
  );
  const byFlowsta = await revoke(ORIGIN, {
    app_agent_pub_key: "matrix-first-key",
  });
  record(
    "nor can a Flowsta site",
    byFlowsta.data?.removed === false && (await linkedNow("matrix-first-key")),
    `${byFlowsta.status} ${JSON.stringify(byFlowsta.data)}`,
  );
  const noToken = await revoke(TOKEN_ORIGIN, {
    app_agent_pub_key: "matrix-token-key",
  });
  record(
    "a link that needs its token is not dropped on its key alone",
    noToken.data?.removed === false && (await linkedNow("matrix-token-key")),
    JSON.stringify(noToken.data),
  );
  const sharedBefore = await op({ op: "connections" });
  record(
    "an unlink that was refused leaves the email shared with the app",
    (sharedBefore.email_grants || []).includes("matrix_token") &&
      "matrix_token" in (sharedBefore.scopes || {}),
    JSON.stringify(sharedBefore.email_grants),
  );
  const lineAfterRefusals = await lastLine();
  record(
    "an unlink that removed nothing writes no activity line",
    lineAfterRefusals.text === lineBefore.text,
    `${lineBefore.text.slice(0, 120)} | ${lineAfterRefusals.text.slice(0, 120)}`,
  );
  const withToken = await revoke(TOKEN_ORIGIN, {
    app_agent_pub_key: "matrix-token-key",
    link_token: "matrix-token-value",
  });
  record(
    "the app drops its own link with its token, and is told so",
    withToken.status === 200 &&
      withToken.data?.removed === true &&
      !(await linkedNow("matrix-token-key")),
    JSON.stringify(withToken.data),
  );
  // The person had shared their email with that app: the unlink ends it,
  // with the app's permissions, and a refused unlink ended neither.
  const sharedAfter = await op({ op: "connections" });
  record(
    "the email shared with an app stops with its own unlink, and its permissions go",
    Array.isArray(sharedAfter.email_grants) &&
      !sharedAfter.email_grants.includes("matrix_token") &&
      !("matrix_token" in (sharedAfter.scopes || {})),
    JSON.stringify({
      grants: sharedAfter.email_grants,
      scopes: Object.keys(sharedAfter.scopes || {}),
    }),
  );
  const lineAfterUnlink = await lastLine();
  record(
    "the app's own unlink is the newest activity line, by the app's name",
    lineAfterUnlink.kind === "app_unlinked" &&
      /Matrix Token disconnected itself/.test(lineAfterUnlink.text),
    `${lineAfterUnlink.kind} ${lineAfterUnlink.text.slice(0, 160)}`,
  );
  const gone = await tok({ link_token: "matrix-token-value" });
  record(
    "after that its token opens nothing",
    gone.status === 403,
    `${gone.status} ${JSON.stringify(gone.data)}`,
  );
  const ownOld = await revoke(SHELL, {
    app_agent_pub_key: "matrix-second-key",
  });
  record(
    "an app on an older SDK drops its own link by its origin and key",
    ownOld.data?.removed === true &&
      !(await linkedNow("matrix-second-key")) &&
      (await linkedNow("matrix-first-key")),
    JSON.stringify(ownOld.data),
  );
  const again = await secret({});
  record(
    "and the origin has one app again",
    again.status === 200 && again.data?.secret_hex === alone.data?.secret_hex,
    `${again.status}`,
  );
  void connections;

  // 9. A real link (auto-approved) hands out a token.
  const APP_CLIENT_ID = process.env.VAULT_MATRIX_APP_CLIENT_ID;
  if (APP_CLIENT_ID) {
    const REAL = "https://hardening-matrix.example";
    const key = fakeAgentKey();
    const link = await raw("/link-identity", {
      method: "POST",
      headers: from(REAL),
      body: {
        app_name: "A name the caller made up",
        client_id: APP_CLIENT_ID,
        app_agent_pub_key: key,
        require_link_token: true,
      },
    });
    const token = link.data?.link_token;
    record(
      "linking hands the app a link token",
      link.status === 200 && typeof token === "string" && token.length === 43,
      `${link.status} ${JSON.stringify(link.data).slice(0, 160)}`,
    );
    const stored = (await ls(null, key)).data?.app_name;
    record(
      "the Vault keeps the name the API verified, not the caller's",
      !!stored && stored !== "A name the caller made up",
      `${stored}`,
    );
    const withIt = await raw(
      `/backup/list?link_token=${encodeURIComponent(token || "")}`,
      { headers: from(REAL) },
    );
    const without = await raw("/backup/list", { headers: from(REAL) });
    record(
      "the new link answers to its token and not without it",
      withIt.status === 200 &&
        without.status === 403 &&
        without.data?.error === "link_token_required",
      `${withIt.status} ${without.status} ${JSON.stringify(without.data)}`,
    );
    const relink = await raw("/link-identity", {
      method: "POST",
      headers: from(REAL),
      body: {
        app_name: "x",
        client_id: APP_CLIENT_ID,
        app_agent_pub_key: key,
        require_link_token: true,
      },
    });
    const oldToken = await raw(
      `/backup/list?link_token=${encodeURIComponent(token || "")}`,
      { headers: from(REAL) },
    );
    record(
      "linking again ends the old token",
      relink.status === 200 &&
        relink.data?.link_token !== token &&
        oldToken.status === 403,
      `${relink.status} ${oldToken.status}`,
    );
    const drop = await revoke(REAL, {
      app_agent_pub_key: key,
      link_token: relink.data?.link_token,
    });
    record(
      "and the app can drop that link",
      drop.data?.removed === true,
      JSON.stringify(drop.data),
    );
  } else {
    record("real link skipped - set VAULT_MATRIX_APP_CLIENT_ID", true);
  }

  // 9b. Locked and still syncing, two apps on one origin: their backups
  // stay apart, as they do unlocked. A second app joins the first on the
  // shared origin before the lock.
  await op({
    op: "connect",
    client_id: "matrix_third",
    app_name: "Matrix Third",
    origin: SHELL,
    app_agent_pub_key: "matrix-third-key",
  });
  const keptSyncing = await op({ op: "lock" });
  const lockedNow = (await raw("/status", { headers: here })).data || {};
  if (keptSyncing.locked === true && lockedNow.syncing_while_locked === true) {
    const bk = (path, body) =>
      raw(path, { method: "POST", headers: from(SHELL), body });
    const storedLocked = await bk("/backup", {
      client_id: "matrix_third",
      app_name: "Matrix Third",
      label: "locked-two-apps",
      data: { n: 3 },
    });
    const ownLocked = await bk("/backup/retrieve", {
      client_id: "matrix_third",
      label: "locked-two-apps",
    });
    const otherLocked = await bk("/backup/retrieve", {
      client_id: "matrix_first",
      label: "locked-two-apps",
    });
    const unnamedLocked = await bk("/backup/retrieve", {
      label: "locked-two-apps",
    });
    const listLocked = await raw("/backup/list?client_id=matrix_third", {
      headers: from(SHELL),
    });
    const listOtherLocked = await raw("/backup/list?client_id=matrix_first", {
      headers: from(SHELL),
    });
    const listUnnamedLocked = await raw("/backup/list", {
      headers: from(SHELL),
    });
    const labels = (r) =>
      (r.data?.apps || []).flatMap((x) =>
        (x.backups || x.labels || []).map((y) => y.label || y),
      );
    const stillLocked = (await raw("/status", { headers: here })).data || {};
    record(
      "locked and syncing, two apps on one origin: an app stores and reads back its own backup",
      storedLocked.status === 200 && ownLocked.status === 200,
      `${storedLocked.status} ${JSON.stringify(storedLocked.data).slice(0, 120)} ${ownLocked.status}`,
    );
    record(
      "locked and syncing, two apps on one origin: the other app does not read it",
      otherLocked.status === 404 &&
        otherLocked.data?.error === "backup_not_found",
      `${otherLocked.status} ${JSON.stringify(otherLocked.data).slice(0, 120)}`,
    );
    record(
      "locked and syncing, two apps on one origin: a request that does not say which app is refused",
      unnamedLocked.status === 403 &&
        unnamedLocked.data?.error === "app_ambiguous" &&
        listUnnamedLocked.status === 403 &&
        listUnnamedLocked.data?.error === "app_ambiguous",
      `${unnamedLocked.status} ${unnamedLocked.data?.error} ${listUnnamedLocked.status} ${listUnnamedLocked.data?.error}`,
    );
    record(
      "locked and syncing, two apps on one origin: each app lists its own backups only",
      listLocked.status === 200 &&
        labels(listLocked).includes("locked-two-apps") &&
        listOtherLocked.status === 200 &&
        !labels(listOtherLocked).includes("locked-two-apps"),
      `${listLocked.status} ${JSON.stringify(listLocked.data).slice(0, 200)} | ${listOtherLocked.status} ${JSON.stringify(labels(listOtherLocked))}`,
    );
    record(
      "and the Vault stayed locked through all of it",
      stillLocked.unlocked === false &&
        stillLocked.syncing_while_locked === true,
      JSON.stringify({
        unlocked: stillLocked.unlocked,
        syncing: stillLocked.syncing_while_locked,
      }),
    );
    const reopened = await vaultFetch(port, "/dev/unlock", {
      method: "POST",
      body: {},
    });
    record(
      "unlocked again after the locked backups",
      reopened.status === 200 &&
        (await until(
          async () =>
            (await raw("/status", { headers: here })).data?.agent_pub_key ===
            me,
          180,
        )),
      `${reopened.status}`,
    );
  } else {
    record(
      "locked-and-syncing backup checks skipped - this Vault does not keep syncing when locked",
      true,
      JSON.stringify({ keptSyncing, syncing: lockedNow.syncing_while_locked }),
    );
    if (keptSyncing.locked === true)
      await vaultFetch(port, "/dev/unlock", { method: "POST", body: {} });
  }

  // 10. Locked: a caller with no history learns no more than unlocked.
  const locked = await vaultFetch(port, "/dev/lock", {
    method: "POST",
    body: {},
  });
  if (locked.status === 200) {
    const sl = await raw("/status", { headers: from(STRANGER) });
    record(
      "locked: a site the person never approved is shown no identity",
      sl.status === 200 &&
        sl.data?.unlocked === false &&
        !sl.data?.agent_pub_key &&
        !sl.data?.did &&
        !sl.data?.active_identity &&
        !sl.headers["x-flowsta-vault-identity"],
      JSON.stringify(sl.data).slice(0, 200),
    );
    const pl = await raw("/status", {
      headers: {
        ...here,
        "Sec-Fetch-Site": "cross-site",
        "Sec-Fetch-Mode": "no-cors",
      },
    });
    record(
      "locked: nor is a page with no Origin",
      pl.status === 200 &&
        !pl.data?.agent_pub_key &&
        !pl.data?.active_identity &&
        !pl.headers["x-flowsta-vault-identity"],
      JSON.stringify(pl.data).slice(0, 200),
    );
    const rl = await raw(q(me), { headers: from(STRANGER) });
    const wl = await raw(q(other), { headers: from(STRANGER) });
    record(
      "locked: a site with no history cannot tell a right guess from a wrong one",
      rl.status === wl.status && strip(rl.data) === strip(wl.data),
      `${rl.status} ${wl.status}`,
    );
    const hl = await raw("/status", {
      headers: { Host: `example.org:${port}` },
    });
    record(
      "locked: a request addressed elsewhere is refused",
      hl.status === 403 && hl.data?.error === "not_addressed_here",
      `${hl.status}`,
    );
    const unlocked = await vaultFetch(port, "/dev/unlock", {
      method: "POST",
      body: {},
    });
    const back = await until(
      async () =>
        (await raw("/status", { headers: here })).data?.agent_pub_key === me,
      180,
    );
    record(
      "unlocked again as the same identity",
      unlocked.status === 200 && back,
      `${unlocked.status}`,
    );
  } else {
    record("locked checks skipped - this instance has no /dev/lock", true);
  }

  // Leave the instance as it was found.
  await raw("/backup/delete", {
    method: "POST",
    headers: from(SHELL),
    body: { client_id: "matrix_third", label: "locked-two-apps" },
  });
  await op({ op: "disconnect", client_id: "matrix_third" });
  await revoke(LINKED, { app_agent_pub_key: "matrix-linked-key" });
  await revoke(SHELL, { app_agent_pub_key: "matrix-first-key" });
}

(async () => {
  console.log(`Bridge matrix — phase: ${PHASE}, origin: ${ORIGIN}`);
  await askForRateLimitExemption();
  if (PHASE === "hardening") {
    await hardeningLeg();
    const passedH = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedH}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "switcher") {
    await switcherLeg();
    const passedS = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedS}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE.startsWith("bulk-move-")) {
    await bulkMoveLeg(PHASE);
    const passedM = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedM}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "v17-devices") {
    await askForRateLimitExemption();
    await signingMoveDevicesLeg();
    const passedV = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedV}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "blocks") {
    await askForRateLimitExemption();
    await runBlocksLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "agreement") {
    await askForRateLimitExemption();
    await runAgreementLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "withdrawn") {
    await askForRateLimitExemption();
    await runWithdrawnLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "solo") {
    await askForRateLimitExemption();
    await runSoloLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "time") {
    await askForRateLimitExemption();
    await runTimeLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "members") {
    await askForRateLimitExemption();
    await runMembersLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "keeper") {
    await askForRateLimitExemption();
    await runKeeperLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "pause") {
    await askForRateLimitExemption();
    await runPauseLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "stage") {
    await askForRateLimitExemption();
    await runStageLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "moved") {
    await askForRateLimitExemption();
    await runMovedLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "lost") {
    await askForRateLimitExemption();
    await runLostLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "nodelist") {
    await askForRateLimitExemption();
    await runNodeListLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "later") {
    await askForRateLimitExemption();
    await runLaterLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "tool") {
    await runToolLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "company") {
    await askForRateLimitExemption();
    await runCompanyLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "join" || PHASE === "openjoin") {
    await askForRateLimitExemption();
    await runJoinLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "mailbox") {
    await askForRateLimitExemption();
    await runMailboxLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "username") {
    await askForRateLimitExemption();
    await runUsernameLeg();
    const passedN = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedN}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "bulk") {
    await bulkLeg();
    const passedB = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedB}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "restart") {
    await restartLeg();
    const passedS = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedS}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "readd") {
    await readdLeg();
    const passedR = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedR}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE.startsWith("moved-off-")) {
    await movedOffLeg(PHASE);
    const passedO = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedO}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE.startsWith("maker-off-")) {
    await makerOffLeg(PHASE);
    const passedM = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedM}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "devices") {
    await devicesLeg();
    const passedD = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedD}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE.startsWith("v16-")) {
    await signingV16Leg(PHASE);
    const passedV = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedV}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "same-key") {
    await sameKeyLeg();
    const passedK = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedK}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "webera" || PHASE.startsWith("move-")) {
    if (PHASE === "webera") await webEraLeg();
    else await moveLeg(PHASE);
    const passedW = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedW}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    if (failures)
      for (const r of results.filter((x) => !x.ok))
        console.log(`  ✗ ${r.name} ${r.detail}`);
    process.exit(failures ? 1 : 0);
  }
  if (PHASE === "create") {
    // A fresh instance has nothing for preflight to check yet.
    await createLeg();
    const passedC = results.filter((r) => r.ok).length;
    console.log(
      `\nRESULT: ${passedC}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
    );
    process.exit(failures ? 1 : 0);
  }
  const { status, baseline } = await preflight();
  const agentKey = status.agent_pub_key;
  const profileName =
    process.env.VAULT_MATRIX_NAME || status.display_name || "Vlah test";

  await guardLegs();

  if (PHASE === "refusal" || PHASE === "all") {
    await quotaRefusalLeg(agentKey);
  }

  if (PHASE === "backup" || PHASE === "all") {
    await backupLegs();
  }

  if (PHASE === "password" || PHASE === "all") {
    await passwordLeg();
  }

  if (PHASE === "grants" || PHASE === "all") {
    await grantsLeg();
  }

  if (PHASE === "full" || PHASE === "all") {
    await rememberedSiteLeg();
  }

  if (PHASE === "full" || PHASE === "all") {
    const identBefore = await api("/dev/identity");
    const quotaBefore = await serverQuota(agentKey);
    const ctx = await happyRow(profileName);
    await deniedRow(ctx, profileName);
    const dbl = await doubleSubmitRow(profileName);
    await lockedRow({ ...ctx, ...dbl }, profileName);
    await coldStartRow({ ...ctx, ...dbl }, profileName);
    await signatureOnlyLeg(baseline.length);
    await profileSyncLeg(identBefore.data?.display_name);

    // Quota accounting: 5 publishes (happy sign+amend, double sign, locked
    // sign, cold sign). Server sync is async — give it a moment.
    if (quotaBefore) {
      await new Promise((r) => setTimeout(r, 10000));
      const quotaAfter = await serverQuota(agentKey);
      record(
        "server quota ticked for every publish",
        quotaAfter && quotaAfter.used === quotaBefore.used + 5,
        `before ${quotaBefore.used}, after ${quotaAfter?.used} (expected +5)`,
      );
    }
  }

  const passed = results.filter((r) => r.ok).length;
  console.log(
    `\nRESULT: ${passed}/${results.length} checks passed${failures ? ` — ${failures} FAILED` : " — ALL GREEN"}`,
  );
  if (failures) {
    console.log("\nFailed checks:");
    for (const r of results.filter((x) => !x.ok))
      console.log(`  ✗ ${r.name} ${r.detail}`);
  }
  process.exit(failures ? 1 : 0);
})().catch((e) => {
  console.error(
    `\nABORTED: ${e.message}${e.cause ? ` (${e.cause.code || ""} ${e.cause.message || e.cause})` : ""}\n${e.stack || ""}`,
  );
  process.exit(2);
});
