#!/usr/bin/env node
// Staging only: marks the email of a staging identity as verified, so the
// identity can be given a username. Staging identities are made with
// addresses nobody reads; production has no such door.
//
//   node scripts/staging-verify-email.mjs                 the identity unlocked in the Vault on port 27777
//   node scripts/staging-verify-email.mjs --port 27778    a test instance
//   node scripts/staging-verify-email.mjs uhCAk...        an agent key given directly
//
// The test key comes from VAULT_MATRIX_TEST_KEY or ~/.config/flowsta/staging-test-key.
import { readFileSync } from 'node:fs';

const API = process.env.FLOWSTA_STAGING_API || 'https://auth-api-staging.flowsta.com';
if (!/staging/.test(API)) {
  console.error('This is for the staging API only.');
  process.exit(2);
}

/** The agent key inside a Flowsta identity, or the key itself. */
export function agentKeyOf(text) {
  const key = String(text ?? '').replace(/^did:flowsta:/, '');
  return /^uhCAk[A-Za-z0-9_-]{48}$/.test(key) ? key : null;
}

export async function verifyEmail(agentKey, testKey, api = API) {
  const response = await fetch(`${api}/api/v1/test/verify-email`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-flowsta-test-key': testKey },
    body: JSON.stringify({ agent_pub_key: agentKey }),
  });
  return { status: response.status, body: await response.json().catch(() => null) };
}

async function main() {
  const args = process.argv.slice(2);
  const portAt = args.indexOf('--port');
  const port = portAt >= 0 ? Number(args[portAt + 1]) : 27777;
  let agentKey = agentKeyOf(args.find((a) => a.startsWith('uhCAk') || a.startsWith('did:flowsta:')));
  if (!agentKey) {
    const status = await fetch(`http://127.0.0.1:${port}/status`).then((r) => r.json()).catch(() => null);
    agentKey = agentKeyOf(status?.did ?? status?.agent_pub_key);
    if (!agentKey) {
      console.error(`No unlocked Vault answered on port ${port}. Unlock the staging Vault, or pass the agent key.`);
      process.exit(1);
    }
  }
  let testKey = process.env.VAULT_MATRIX_TEST_KEY || '';
  if (!testKey) {
    try { testKey = readFileSync(`${process.env.HOME}/.config/flowsta/staging-test-key`, 'utf8').trim(); } catch { /* none */ }
  }
  if (!testKey) {
    console.error('No staging test key (VAULT_MATRIX_TEST_KEY or ~/.config/flowsta/staging-test-key).');
    process.exit(1);
  }
  const { status, body } = await verifyEmail(agentKey, testKey);
  if (status === 200) {
    console.log(`Email marked verified for ${agentKey.slice(0, 12)}... on staging. A username can now be set in the Vault.`);
    return;
  }
  console.error(`Staging answered ${status}: ${body?.error ?? 'no answer'}`);
  process.exit(1);
}

if (import.meta.url === `file://${process.argv[1]}`) await main();
