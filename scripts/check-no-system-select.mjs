// The system's own drop-down list cannot be styled, so the app has none:
// a few choices are shown (ui/Choice), more open in ui/DropDown, and
// ui/Pick chooses between the two. This fails the build when a <select>
// comes back.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

const found = [];
const walk = (dir) => {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path);
    else if (/\.tsx$/.test(name)) {
      readFileSync(path, "utf8")
        .split("\n")
        .forEach((line, i) => {
          if (/<select[\s>]/.test(line)) found.push(`${path}:${i + 1}`);
        });
    }
  }
};
walk("src");
if (found.length) {
  console.error(`A <select> was added. Use ui/Pick, ui/Choice or ui/DropDown:\n${found.join("\n")}`);
  process.exit(1);
}
console.log("no system drop-downs (every pick is the app's own part)");
