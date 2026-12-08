// Turns the repo's docs/ folder (the one source of truth, plain GitHub-readable Markdown with no frontmatter) into
// the site's content, and writes the Markdown copies agents read:
//
//   src/content/docs/docs/<slug>.md   Starlight pages at /docs/<slug>/: title from the first "# " heading, links
//                                     rewritten to site URLs
//   src/content/docs/docs/index.md    /docs/: every page, by sidebar group
//   public/docs/<slug>.md             the page as Markdown, links pointing at the other .md copies
//   public/llms.txt                   an index of every page (llmstxt.org), at the site's root by convention
//   public/llms-full.txt              every page in one file
//   public/_redirects                 each page's old address at the root (/work/, /work.md) to its /docs/ one, and
//                                     a moved page's old addresses (site.config.mjs `moved`) to its new ones
//
// Run before `astro dev` and `astro build` (package.json does it). Generated files are gitignored.
// Adapted from Fleetlayer's site (Apache 2.0, see NOTICE): `unpublished` takes folders, and the index names the site.

import { readFile, writeFile, mkdir, rm, readdir, copyFile } from "node:fs/promises";
import { dirname, join, relative, resolve, posix } from "node:path";
import { fileURLToPath } from "node:url";
import { site as SITE, pages as PAGES, repo as REPO, docsBase as BASE, moved as MOVED } from "../site.config.mjs";

const siteDir = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoDir = resolve(siteDir, "..");
const docsDir = join(repoDir, "docs");
const contentRoot = join(siteDir, "src/content/docs");
const contentDir = join(contentRoot, BASE);
const publicRoot = join(siteDir, "public");
const publicDir = join(publicRoot, BASE);
// A doc's address on the site, and its Markdown copy's.
const pageUrl = (slug) => `/${BASE}/${slug}/`;
const mdUrl = (slug) => `${SITE.url}/${BASE}/${slug}.md`;

async function walk(dir) {
  const out = [];
  for (const entry of await readdir(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) out.push(...(await walk(path)));
    else if (entry.name.endsWith(".md")) out.push(path);
  }
  return out;
}

// docs/plugins/pages.md -> plugins/pages
const slugOf = (file) => relative(docsDir, file).replace(/\.md$/, "").split("\\").join("/");

const published = new Map(PAGES.map((p) => [p.file, p]));

function splitTitle(source, file) {
  const lines = source.split("\n");
  const i = lines.findIndex((l) => l.trim() !== "");
  if (!lines[i]?.startsWith("# ")) throw new Error(`${file}: the first line must be a "# Title" heading`);
  const title = lines[i].slice(2).trim();
  const body = lines.slice(i + 1).join("\n").replace(/^\n+/, "");
  return { title, body };
}

// The first sentence of the first paragraph, as the page's description.
function describe(body) {
  const para = body
    .split(/\n\s*\n/)
    .map((p) => p.trim())
    .find((p) => p && !/^(#|```|\||- |\d+\. |>|<)/.test(p));
  if (!para) return undefined;
  const flat = para.replace(/\s+/g, " ").replace(/\*\*|`/g, "").replace(/\[([^\]]+)\]\([^)]+\)/g, "$1");
  const m = flat.match(/^.+?[.!?](?=\s|$)/);
  return (m ? m[0] : flat).slice(0, 300);
}

// Rewrites relative Markdown links. A link to another published doc goes to its page (or its .md copy); a link to
// anything else in the repo goes to GitHub. Code fences are left alone.
function rewriteLinks(body, file, toUrl) {
  const fromDir = dirname(relative(repoDir, file));
  let inFence = false;
  return body
    .split("\n")
    .map((line) => {
      if (/^\s*(```|~~~)/.test(line)) inFence = !inFence;
      if (inFence) return line;
      return line.replace(/(\]\()([^)\s]+)(\))/g, (all, open, target, close) => {
        if (/^([a-z]+:|#|\/)/i.test(target)) return all;
        const [path, anchor] = target.split("#");
        const repoPath = posix.normalize(posix.join(fromDir.split("\\").join("/"), path));
        const hash = anchor ? `#${anchor}` : "";
        if (repoPath.startsWith("docs/") && repoPath.endsWith(".md")) {
          const slug = repoPath.slice(5, -3);
          if (published.has(slug)) return `${open}${toUrl(slug)}${hash}${close}`;
        }
        const kind = /\.[a-z0-9]+$/i.test(repoPath) ? "blob" : "tree";
        return `${open}${REPO}/${kind}/main/${repoPath}${hash}${close}`;
      });
    })
    .join("\n");
}

// Boolean schemas inside properties, items and the like, as {} (true) or { not: {} } (false).
function withoutBooleanSchemas(node, key) {
  if (Array.isArray(node)) return node.map((v) => withoutBooleanSchemas(v));
  if (node && typeof node === "object") {
    const out = {};
    for (const [k, v] of Object.entries(node)) {
      if (typeof v === "boolean" && key === "properties") out[k] = v ? {} : { not: {} };
      else if (typeof v === "boolean" && ["items", "additionalProperties", "schema"].includes(k)) out[k] = v ? {} : { not: {} };
      else out[k] = withoutBooleanSchemas(v, k);
    }
    return out;
  }
  return node;
}

async function main() {
  await rm(contentRoot, { recursive: true, force: true });
  await rm(publicDir, { recursive: true, force: true });
  await mkdir(contentDir, { recursive: true });

  // The API reference reads a copy of ../api/openapi.json in which boolean schemas (`true`, valid OpenAPI 3.1) become
  // `{}`, which starlight-openapi can render. The copy is gitignored; astro.config.mjs points the plugin at it.
  await writeFile(join(siteDir, ".openapi.json"), JSON.stringify(withoutBooleanSchemas(JSON.parse(await readFile(join(repoDir, "api/openapi.json"), "utf8"))), null, 1));

  // The spec itself, as published, at /api/openapi.json.
  await mkdir(join(publicRoot, "api"), { recursive: true });
  await copyFile(join(repoDir, "api/openapi.json"), join(publicRoot, "api/openapi.json"));

  // The installer lives at the repo root (one source); the site serves a copy at /install.sh.
  await rm(join(publicRoot, "install.sh"), { force: true });
  await copyFile(join(repoDir, "install.sh"), join(publicRoot, "install.sh")).catch((e) => {
    if (e.code !== "ENOENT") throw e;
  });

  const files = await walk(docsDir);
  const known = new Set(files.map(slugOf));
  for (const p of PAGES) if (!known.has(p.file)) throw new Error(`site.config.mjs lists docs/${p.file}.md, which doesn't exist`);

  const unpublished = (s) => SITE.unpublished.some((u) => (u.endsWith("/") ? s.startsWith(u) : s === u));
  const unlisted = [...known].filter((s) => !published.has(s) && !unpublished(s));
  if (unlisted.length) {
    console.warn(`sync-docs: not on the site yet (add to site.config.mjs pages or unpublished): ${unlisted.join(", ")}`);
  }

  const docs = [];
  for (const file of files) {
    const slug = slugOf(file);
    const page = published.get(slug);
    if (!page) continue;
    const source = await readFile(file, "utf8");
    const { title, body } = splitTitle(source, relative(repoDir, file));
    const description = page.description ?? describe(body);

    const siteBody = rewriteLinks(body, file, pageUrl);
    const front = [
      "---",
      `title: ${JSON.stringify(page.title ?? title)}`,
      description ? `description: ${JSON.stringify(description)}` : null,
      `editUrl: ${JSON.stringify(`${REPO}/edit/main/docs/${slug}.md`)}`,
      page.label ? `sidebar:\n  label: ${JSON.stringify(page.label)}` : null,
      "---",
      "",
    ]
      .filter((l) => l !== null)
      .join("\n");
    const out = join(contentDir, `${slug}.md`);
    await mkdir(dirname(out), { recursive: true });
    await writeFile(out, front + siteBody);

    const mdBody = rewriteLinks(body, file, mdUrl);
    const markdown = `# ${page.title ?? title}\n\n${mdBody}`;
    const mdOut = join(publicDir, `${slug}.md`);
    await mkdir(dirname(mdOut), { recursive: true });
    await writeFile(mdOut, markdown);

    docs.push({ slug, title: page.title ?? title, description, group: page.group, markdown });
  }

  // llms.txt: the order and groups of the sidebar.
  const groups = [];
  for (const p of PAGES) {
    const doc = docs.find((d) => d.slug === p.file);
    let g = groups.find((x) => x.name === p.group);
    if (!g) groups.push((g = { name: p.group, docs: [] }));
    g.docs.push(doc);
  }
  const homepage = await readFile(join(siteDir, "src/homepage.md"), "utf8");
  const index = [
    `# ${SITE.title}`,
    "",
    `> ${SITE.summary}`,
    "",
    `Every page is also served as Markdown: add \`.md\` to its address. All of them in one file: ${SITE.url}/llms-full.txt. Source: ${REPO}.`,
    "",
    `- [${SITE.title}, in one page](${SITE.url}/index.md): what it is, who it's for and how to start`,
    ...groups.flatMap((g) => [
      "",
      `## ${g.name}`,
      "",
      ...g.docs.map((d) => `- [${d.title}](${mdUrl(d.slug)})${d.description ? `: ${d.description}` : ""}`),
    ]),
    "",
  ].join("\n");
  await writeFile(join(publicRoot, "llms.txt"), index);
  await writeFile(join(publicRoot, "index.md"), homepage);

  // /docs/: every page by group, so the address works on its own.
  const listing = groups
    .map((g) => [`## ${g.name}`, "", ...g.docs.map((d) => `- [${d.title}](LINK:${d.slug})${d.description ? `: ${d.description}` : ""}`)].join("\n"))
    .join("\n\n");
  const intro = `Everything about running ${SITE.title}: start with [Getting started](LINK:solo), Quietdeck solo on your own computer, or [run your own deck](LINK:run-your-own-deck) on a server for agents on several machines, then the guides for what you want to do.`;
  const docsIndex = (link) => `${intro}\n\n${listing}\n`.replace(/LINK:([a-z0-9/-]+)/g, (_, s) => link(s));
  await writeFile(
    join(contentDir, "index.md"),
    `---\ntitle: "Documentation"\ndescription: "Every page of ${SITE.title}'s docs and guides."\nsidebar:\n  hidden: true\n---\n\n${docsIndex(pageUrl)}`,
  );
  await writeFile(join(publicRoot, `${BASE}.md`), `# Documentation\n\n${docsIndex(mdUrl)}`);

  // The pages' old addresses at the root, from before /docs/: links in older messages and agent instructions keep working.
  const redirects = docs.flatMap((d) => [
    `/${d.slug} /${BASE}/${d.slug}/ 301`,
    `/${d.slug}/ /${BASE}/${d.slug}/ 301`,
    `/${d.slug}.md /${BASE}/${d.slug}.md 301`,
  ]);
  for (const [from, to] of Object.entries(MOVED)) {
    if (!docs.some((d) => d.slug === to)) throw new Error(`site.config.mjs moves ${from} to ${to}, which isn't published`);
    if (known.has(from)) throw new Error(`site.config.mjs moves ${from}, but docs/${from}.md still exists`);
    for (const prefix of [`/${BASE}/`, "/"]) {
      redirects.push(`${prefix}${from} /${BASE}/${to}/ 301`, `${prefix}${from}/ /${BASE}/${to}/ 301`, `${prefix}${from}.md /${BASE}/${to}.md 301`);
    }
  }
  redirects.push(`/api/v1/* /${BASE}/api/v1/:splat 301`);
  await writeFile(join(publicRoot, "_redirects"), redirects.join("\n") + "\n");

  const ordered = PAGES.map((p) => docs.find((d) => d.slug === p.file));
  const full = [homepage.trim(), ...ordered.map((d) => `<!-- ${SITE.url}${pageUrl(d.slug)} -->\n\n${d.markdown.trim()}`)].join(
    "\n\n---\n\n",
  );
  await writeFile(join(publicRoot, "llms-full.txt"), full + "\n");

  console.log(`sync-docs: ${docs.length} pages`);
}

main().catch((err) => {
  console.error(err.message);
  process.exit(1);
});
