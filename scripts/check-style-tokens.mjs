// Vault 2.0 moves every color to the theme tokens in src/theme.css. Until the
// restyle is finished the old pages still use raw colors (bg-gray-800,
// text-amber-400, #fbbf24 ...). This holds the count of raw colors per file
// in scripts/style-tokens-baseline.json and fails when a file's count rises
// or a new file has any, so the number only goes down.
//
//   node scripts/check-style-tokens.mjs            check against the baseline
//   node scripts/check-style-tokens.mjs --update   write the baseline (after a
//                                                  restyle lowered the counts)
import { readdirSync, readFileSync, statSync, writeFileSync, existsSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const src = join(root, 'src');
const baselinePath = join(root, 'scripts', 'style-tokens-baseline.json');

// Tailwind's own palette names, and the two palettes the old look defined.
const PALETTE = 'slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose|white|black|primary|secondary';
const PROPERTY = 'bg|text|border|ring|ring-offset|outline|divide|from|via|to|fill|stroke|shadow|decoration|placeholder|caret|accent';
const UTILITY = new RegExp(`(?<![\\w-])(?:${PROPERTY})-(?:${PALETTE})(?:-\\d{2,3})?(?:/\\d{1,3})?(?![\\w-])`, 'g');
const LITERAL = /#[0-9a-fA-F]{3,8}\b|rgba?\(/g;

// Where a raw color is right: the token file itself, and the seal and the
// logo, whose colors are the drawing.
const ALLOWED = new Set(['theme.css', 'components/ui/Picture.tsx', 'components/ui/Band.tsx', 'components/ui/RichCard.tsx', 'lib/picture.ts']);

const counts = {};
(function walk(dir) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path);
    else if (/\.(tsx|ts|css)$/.test(name) && !/\.test\.ts$/.test(name)) {
      const rel = relative(src, path).split('\\').join('/');
      if (ALLOWED.has(rel)) continue;
      const text = readFileSync(path, 'utf8');
      const n = (text.match(UTILITY) || []).length + (text.match(LITERAL) || []).length;
      if (n) counts[rel] = n;
    }
  }
})(src);

const total = Object.values(counts).reduce((a, b) => a + b, 0);

if (process.argv.includes('--update')) {
  const sorted = Object.fromEntries(Object.entries(counts).sort(([a], [b]) => a.localeCompare(b)));
  writeFileSync(baselinePath, JSON.stringify(sorted, null, 2) + '\n');
  console.log(`style tokens: baseline written, ${total} raw colors in ${Object.keys(counts).length} files`);
  process.exit(0);
}

if (!existsSync(baselinePath)) {
  console.error('style tokens: no baseline; run with --update once');
  process.exit(1);
}
const baseline = JSON.parse(readFileSync(baselinePath, 'utf8'));
const worse = [];
for (const [file, n] of Object.entries(counts)) {
  const was = baseline[file] ?? 0;
  if (n > was) worse.push(`${file}: ${was} -> ${n}`);
}
const before = Object.values(baseline).reduce((a, b) => a + b, 0);
if (worse.length) {
  console.error('style tokens: raw colors were added. Use the tokens in src/theme.css (bg-surface, text-fg, border-line ...):\n' + worse.join('\n'));
  process.exit(1);
}
console.log(`style tokens: ${total} raw colors left in ${Object.keys(counts).length} files (baseline ${before})` + (total < before ? '; lower than the baseline: run with --update to keep the gain' : ''));
