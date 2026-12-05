/**
 * A report as separate items, for the Focus screen: every list item with a control in it (a `<Default>`, an `<Ask>`, a
 * `<QuestionPanel>`), and every control that stands on its own under a group ("Archive all" under the Archive part,
 * with the lists it covers). Plain bullets with no control (FYI lines) aren't items: nothing waits on them.
 */
export type ReportItem = {
  /** Stable while the report changes: the control's id, else its cards ("c_93"), else its place. */
  key: string;
  /** The headings it sits under ("Inbox", "Needs you"). */
  section: string[];
  /** The item's bold lead, or the group's heading. */
  title: string;
  /** The rest, as Markdown with the control in it, ready for ReportBody. */
  body: string;
  /** One line of plain text for the list. */
  preview: string;
  /** The cards its defaults name, and the ids of its questions. */
  cards: number[];
  asks: string[];
  /** Its defaults' keys (defaultKey), for changes. */
  defaults: string[];
};

const CONTROL = /<(Default|Ask|QuestionPanel)\b([^>]*)>([^<]*)</g;
const HAS_CONTROL = /<(Default|Ask|QuestionPanel)\b/;
const LIST_ITEM = /^(\d+[.)]|[-*+])\s+/;

function attr(attrs: string, name: string): string | undefined {
  return new RegExp(`\\b${name}="([^"]*)"`).exec(attrs)?.[1];
}

function cardsOf(list: string | undefined): number[] {
  return (list ?? "")
    .split(/[\s,]+/)
    .filter(Boolean)
    .map((c) => Number(c.replace(/^c_/, "")))
    .filter((n) => Number.isInteger(n));
}

function controls(text: string) {
  const cards: number[] = [];
  const asks: string[] = [];
  const defaults: string[] = [];
  const abouts: string[] = [];
  for (const m of text.matchAll(CONTROL)) {
    const attrs = m[2] ?? "";
    const id = attr(attrs, "id");
    const c = attr(attrs, "cards");
    abouts.push((m[3] ?? "").trim());
    if (m[1] === "Default") {
      cards.push(...cardsOf(c));
      defaults.push(id ?? `cards:${c ?? ""}`);
    } else if (id) asks.push(id);
  }
  return { cards, asks, defaults, abouts };
}

/** Plain words: no tags, no Markdown marks. */
function plain(md: string): string {
  return md
    .replace(/<(Default|Ask|QuestionPanel)\b[^>]*>[^<]*<\/\1>/g, "")
    .replace(/<[^>]+>/g, "")
    .replace(/^\s*([-*+]|\d+[.)])\s+/gm, "")
    .replace(/[*_`#>]/g, "")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\s*\n\s*/g, " · ")
    .replace(/\s+/g, " ")
    .replace(/^( · )+|( · )+$/g, "")
    .trim();
}

/** Splits "**Lead.** the rest" into the lead (without its last full stop or colon) and the rest. */
/** A title longer than this reads as a paragraph in Focus's heading. */
const TITLE_MAX = 90;

/**
 * An item's first sentence as a heading-sized title, and the words left over for the body. "obsidian-livesync PR
 * 1381: vrtmrz wants the separate branch…" is titled "obsidian-livesync PR 1381"; a long sentence without such a
 * label keeps its first sentence; failing both, it's cut at a word, and the body keeps the whole text so nothing is
 * lost.
 */
export function shorten(md: string): { title: string; rest: string } {
  const text = md.trim();
  const whole = plain(text).replace(/[.:]\s*$/, "");
  if (whole.length <= TITLE_MAX) return { title: whole, rest: "" };
  // A label before a colon ("API v2 choice for sc-7951: making…"), not a time (10:30) or a URL.
  const colon = /^(.{8,70}?):\s+(\S[\s\S]*)$/.exec(text);
  if (colon && !/https?$/.test(colon[1])) return { title: plain(colon[1]).trim(), rest: colon[2] };
  const sentence = /^(.{20,}?[.?!])\s+(\S[\s\S]*)$/.exec(text);
  if (sentence && plain(sentence[1]).length <= TITLE_MAX) {
    return { title: plain(sentence[1]).replace(/\.$/, ""), rest: sentence[2] };
  }
  const cut = whole.lastIndexOf(" ", 70);
  return { title: `${whole.slice(0, cut > 30 ? cut : 70)}…`, rest: text };
}

function lead(md: string): { title: string; rest: string; label: boolean } | null {
  const m = /^\*\*(.+?)\*\*([:.]?)\s*/s.exec(md);
  if (!m) return null;
  // "**Acme's API v2 request:** they want…": a bold lead ending in a colon is a label, whatever follows it.
  const label = /:\s*$/.test(m[1]) || m[2] === ":";
  return { title: m[1].replace(/[.:]\s*$/, "").trim(), rest: md.slice(m[0].length), label };
}

export function reportItems(markdown: string): ReportItem[] {
  const lines = markdown.split("\n");
  const items: ReportItem[] = [];
  let h1 = "";
  let h2 = "";
  // Where a group's text starts: after the last heading of the top level, or the last item taken.
  let groupStart = 0;
  let fence = false;
  const used = new Set<string>();
  const push = (item: Omit<ReportItem, "key" | "cards" | "asks" | "defaults" | "preview">, text: string) => {
    const c = controls(text);
    let key = c.asks[0] ?? c.defaults[0]?.replace(/^cards:/, "").split(/[\s,]+/)[0] ?? `item-${items.length + 1}`;
    while (used.has(key)) key += "+";
    used.add(key);
    const title = item.title || c.abouts[0] || "Untitled";
    items.push({
      ...item,
      title,
      key,
      cards: c.cards,
      asks: c.asks,
      defaults: c.defaults,
      preview: (plain(item.body) || c.abouts.join(" · ")).slice(0, 160),
    });
  };
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (/^\s*```/.test(line)) fence = !fence;
    if (fence) continue;
    const heading = /^(#{1,3})\s+(.*)$/.exec(line);
    if (heading) {
      if (heading[1].length === 1) {
        h1 = heading[2].trim();
        h2 = "";
        groupStart = i + 1;
      } else h2 = heading[2].trim();
      continue;
    }
    if (LIST_ITEM.test(line)) {
      // The item and its indented lines (blank lines inside it included).
      let j = i + 1;
      while (
        j < lines.length &&
        (/^\s+\S/.test(lines[j]) || (lines[j].trim() === "" && /^\s+\S/.test(lines[j + 1] ?? "")))
      )
        j++;
      const text = lines.slice(i, j).join("\n");
      if (HAS_CONTROL.test(text)) {
        const marker = LIST_ITEM.exec(line)?.[0] ?? "";
        // Without the list marker, and dedented, so it renders as paragraphs.
        const own = [
          line.slice(marker.length),
          ...lines.slice(i + 1, j).map((l) => l.replace(new RegExp(`^\\s{0,${Math.max(marker.length, 2)}}`), "")),
        ].join("\n");
        const trimmed = own.trim();
        const split = lead(trimmed);
        let title = split?.title ?? "";
        let body = (split ? split.rest : trimmed).trim();
        // "**docs** finished the guides…": the bold part is only the sentence's subject, so the title is the whole
        // first sentence, up to its control.
        if (!split || (!split.label && /^[a-z(]/.test(body))) {
          const cut = trimmed.search(HAS_CONTROL);
          const first = cut === -1 ? trimmed : trimmed.slice(0, cut);
          const short = shorten(first);
          title = short.title;
          body = [short.rest, cut === -1 ? "" : trimmed.slice(cut).trim()].filter(Boolean).join("\n\n");
        } else if (title.length > TITLE_MAX) {
          const short = shorten(title);
          title = short.title;
          body = [short.rest, body].filter(Boolean).join("\n\n");
        }
        push({ section: [h1, h2].filter(Boolean), title, body }, text);
        groupStart = j;
      }
      i = j - 1;
      continue;
    }
    if (HAS_CONTROL.test(line) && /^\s*</.test(line)) {
      // A control on its own: the group's, with everything since the group started (its lists, its smaller headings).
      const body = lines
        .slice(groupStart, i + 1)
        .filter((l) => !/^---\s*$/.test(l))
        .map((l) => l.replace(/^##+\s+/, "### "))
        .join("\n")
        .trim();
      // One group heading in it ("Newsletters and receipts"): that's the title, and leaves the body.
      const headings = body.match(/^### .*$/gm) ?? [];
      const title = headings.length === 1 ? headings[0].slice(4).trim() : h1 || h2;
      push(
        {
          section: [h1].filter(Boolean),
          title,
          body: headings.length === 1 ? body.replace(headings[0], "").trim() : body,
        },
        line,
      );
      groupStart = i + 1;
    }
  }
  return items;
}
