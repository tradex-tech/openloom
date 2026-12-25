import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(process.cwd(), "src");
const EXT_RE = /\.(ts|tsx|json|css)$/;
const EMOJI_RE = /[\p{Extended_Pictographic}\uFE0F]/gu;
const ALLOWED = new Set(["\u00A9", "\u00AE", "\u2122"]);

const violations = [];

function walk(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walk(full);
    } else if (EXT_RE.test(entry.name)) {
      const content = fs.readFileSync(full, "utf8");
      const lines = content.split(/\r?\n/);
      lines.forEach((line, idx) => {
        const matches = line.match(EMOJI_RE);
        if (!matches) return;
        const bad = matches.filter((ch) => !ALLOWED.has(ch));
        if (bad.length > 0) {
          violations.push({
            file: path.relative(process.cwd(), full),
            line: idx + 1,
            chars: [...new Set(bad)].join(" "),
          });
        }
      });
    }
  }
}

walk(ROOT);

if (violations.length > 0) {
  console.error("UI emoji policy violation(s) found:");
  for (const v of violations) {
    console.error(`  ${v.file}:${v.line} -> ${v.chars}`);
  }
  process.exit(1);
}

console.log("OK: 0 UI emojis found");
