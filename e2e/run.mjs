// Runs WebdriverIO against the test build, the same way on every platform.
//   node e2e/run.mjs              fresh profile: first launch and creating an identity
// Anything after the mode goes to wdio (e.g. --spec e2e/specs/fresh/launch.e2e.ts).
//
// With nothing after the mode, the specs in ALONE each get a profile of
// their own after the rest have run: they make an agreement or a team, which
// a new identity's signatures for the month allow and the journey's identity,
// having spent them, does not.
import { spawnSync } from "node:child_process";

const ALONE = ["e2e/specs/fresh/12-agreement-paths.e2e.ts", "e2e/specs/fresh/13-team-rules.e2e.ts", "e2e/specs/fresh/14-club.e2e.ts", "e2e/specs/fresh/15-creations.e2e.ts", "e2e/specs/fresh/16-team-blocks.e2e.ts", "e2e/specs/fresh/17-team-two-people.e2e.ts", "e2e/specs/fresh/18-team-joining.e2e.ts", "e2e/specs/fresh/19-team-suspension.e2e.ts"];
const [mode = "fresh", ...rest] = process.argv.slice(2);
const env = { ...process.env, VAULT_E2E_MODE: mode };
const wdio = (args, keepShots = false) => spawnSync("npx", ["wdio", "run", "e2e/wdio.conf.ts", ...args], { stdio: "inherit", env: keepShots ? { ...env, VAULT_E2E_KEEP_SHOTS: "1" } : env, shell: process.platform === "win32" }).status ?? 1;

if (rest.length || mode !== "fresh") process.exit(wdio(rest));
// Left out by name: wdio reads a path here against the config's folder.
let failed = wdio(ALONE.flatMap((spec) => ["--exclude", spec.split("/").pop().replace(".e2e.ts", "")]));
for (const spec of ALONE) failed = wdio(["--spec", spec], true) || failed;
process.exit(failed);
