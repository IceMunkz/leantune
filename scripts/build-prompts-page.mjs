// Fills the prompt cards in docs/prompts.html, and the Easy mode prompt in
// docs/easy.html and docs/ai-guide.html, from the files in prompts/.
// The .md files are the source of truth; run this after editing one:
//   node scripts/build-prompts-page.mjs          (rewrite the page)
//   node scripts/build-prompts-page.mjs --check  (exit 1 if the page is stale)
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const pagePath = join(root, "docs", "prompts.html");

// Order on the page, and which prompts only read.
const groups = {
  main: [
    ["easy-mode", "changes"],
    ["tune-up", "changes"],
    ["check-only", "read"],
    ["check-tweaks", "read"],
    ["fix-stutter", "changes"],
    ["game-settings", "changes"],
    ["new-pc", "changes"],
    ["clean-up", "changes"],
    ["bios-checklist", "read"],
    ["undo", "changes"],
  ],
  lowend: [
    ["low-end-tune-up", "changes"],
    ["low-end-game-settings", "changes"],
    ["upgrade-advice", "read"],
  ],
};
const known = new Set(Object.values(groups).flat().map(([id]) => id));

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

// Just enough Markdown for the intro paragraphs: links, bold, italics, code.
function inline(md) {
  let s = esc(md);
  s = s.replace(/`([^`]+)`/g, "<code>$1</code>");
  s = s.replace(/\*\*([^*]+)\*\*/g, "<b>$1</b>");
  s = s.replace(/\*([^*]+)\*/g, "<i>$1</i>");
  s = s.replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_, text, href) => {
    const m = href.match(/^([a-z0-9-]+)\.md(#.*)?$/);
    if (m && known.has(m[1])) href = `#${m[1]}`;
    else if (m && m[1] === "which-ai") href = "#which-ai";
    else if (/^README\.md/.test(href)) href = "#how";
    else if (href.startsWith("../docs/")) href = href.slice("../docs/".length);
    return `<a href="${href}">${text}</a>`;
  });
  return s;
}

// Replaces what's between a page's prompts:<group> markers.
function fill(html, name, group, content) {
  const start = `<!-- prompts:${group}:start -->`;
  const end = `<!-- prompts:${group}:end -->`;
  const a = html.indexOf(start);
  const b = html.indexOf(end);
  if (a < 0 || b < a) throw new Error(`${name} is missing the ${start} ... ${end} markers`);
  return html.slice(0, a + start.length) + "\n" + content + "\n      " + html.slice(b);
}

function parse(id) {
  const md = readFileSync(join(root, "prompts", `${id}.md`), "utf8").replace(/\r\n/g, "\n");
  const title = md.match(/^# (.+)$/m)[1].trim();
  const block = md.match(/```text\n([\s\S]*?)```/);
  if (!block) throw new Error(`prompts/${id}.md has no \`\`\`text block`);
  const paras = (text) =>
    text
      .split(/\n\s*\n/)
      .map((p) => p.replace(/\n/g, " ").trim())
      .filter((p) => p && !p.startsWith("# ") && !p.startsWith("Copy everything") && !p.startsWith("[How to use"));
  const before = paras(md.slice(0, block.index));
  const after = paras(md.slice(block.index + block[0].length));
  return { id, title, prompt: block[1].replace(/\n+$/, ""), before, after };
}

function card({ id, title, prompt, before, after }, kind) {
  const badge =
    kind === "read"
      ? '<span class="badge b-safe">Read-only</span>'
      : '<span class="badge b-moderate">Changes things after you say yes</span>';
  return [
    `      <article class="prompt-card" id="${id}" aria-labelledby="h-${id}">`,
    `        <div class="prompt-head"><h3 id="h-${id}">${esc(title)}</h3>${badge}</div>`,
    ...before.map((p) => `        <p>${inline(p)}</p>`),
    `        <div class="prompt-box">`,
    `          <div class="prompt-bar"><span>Prompt</span><button class="btn btn-primary btn-sm copy" type="button" data-copy="p-${id}">Copy prompt</button></div>`,
    `          <pre id="p-${id}" tabindex="0"><code>${esc(prompt)}</code></pre>`,
    `        </div>`,
    ...after.map((p) => `        <p class="muted">${inline(p)}</p>`),
    `      </article>`,
  ].join("\n");
}

// The two guides show only the Easy mode prompt box, without the card around it.
const easyBox = [
  `      <div class="prompt-box">`,
  `        <div class="prompt-bar"><span>The prompt</span><button class="btn btn-primary btn-sm copy" type="button" data-copy="p-easy-mode">Copy prompt</button></div>`,
  `        <pre id="p-easy-mode" tabindex="0"><code>${esc(parse("easy-mode").prompt)}</code></pre>`,
  `      </div>`,
].join("\n");
const guides = ["docs/easy.html", "docs/ai-guide.html"].map((name) => {
  const path = join(root, name);
  const before = readFileSync(path, "utf8");
  return { name, path, before, after: fill(before, name, "easy", easyBox) };
});

let page = readFileSync(pagePath, "utf8");
let out = page;
for (const [group, list] of Object.entries(groups)) {
  const cards = list.map(([id, kind]) => card(parse(id), kind)).join("\n");
  out = fill(out, "docs/prompts.html", group, cards);
}

const pages = [{ name: "docs/prompts.html", path: pagePath, before: page, after: out }, ...guides];
if (process.argv.includes("--check")) {
  const stale = pages.filter((p) => p.before !== p.after).map((p) => p.name);
  if (stale.length) {
    console.error(`out of date: ${stale.join(", ")}. Run node scripts/build-prompts-page.mjs`);
    process.exit(1);
  }
  console.log(`up to date: ${pages.map((p) => p.name).join(", ")}`);
} else {
  for (const p of pages) writeFileSync(p.path, p.after);
  console.log(`wrote ${pages.map((p) => p.name).join(", ")}`);
}
