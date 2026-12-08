// A Work entry's session line, `<Session name="tab@node"/>` (sc-11232): Work is status only, and this names the session
// an entry is about. The report shows "on <machine>" with the session's menu; the Parked part and History show the words
// alone. The entry's own text names the session, so the tab@node address shows only in the menu.
import { SessionMenu } from "@/components/SessionMenu";
import { splitAddress } from "@/lib/documents";

/**
 * `<Session name="tab@node"/>` under an entry: "on <machine>", the session's menu (summary, Open
 * transcript, Park, Snooze, Ignore). `about` is the entry's headline, added by withSessionTags for Park's note.
 */
export function Session({ name, about }: { name?: string; about?: string }) {
  if (!name) return null;
  return (
    <span className="report-session -ml-1.5 flex">
      <SessionMenu session={name} about={about || name} named />
    </span>
  );
}

/** A session line where nothing can be pressed (History, the Parked part): "on <machine>" alone. */
export function SessionName({ name }: { name?: string }) {
  const at = name ? splitAddress(name) : null;
  if (!at) return null;
  return (
    <span className="report-session flex text-sm text-muted" title={name}>
      on {at.node}
    </span>
  );
}

/** A `<Session name="…"/>` tag, self-closing or closed: its name is the first group. */
const SESSION_TAG = /<Session\s+[^>]*?\bname="([^"]*)"[^>]*?\/?>(?:\s*<\/Session>)?/g;

/** An entry's headline for Park's note: its bold lead, else its first line, without list markers or Markdown. */
function headline(item: string): string {
  const first = item.split("\n")[0].replace(/^(?:[-*]|\d{1,3}\.)\s+/, "");
  const bold = /^\*\*(.+?)\*\*/.exec(first);
  return (bold ? bold[1] : first)
    .replace(/[*`]/g, "")
    .replace(/[.:]+$/, "")
    .replace(/"/g, "'")
    .replace(/[<>]/g, "")
    .trim()
    .slice(0, 200);
}

/**
 * Each `<Session name="tab@node"/>` (written self-closing, as the overseer does) as an open and closed tag, with the
 * entry's headline as `about`, so markdown-to-jsx renders it as one element whatever it makes of a self-closing tag.
 */
export function withSessionTags(markdown: string): string {
  let about = "";
  return markdown
    .split("\n")
    .map((line) => {
      if (/^(?:[-*]|\d{1,3}\.)\s/.test(line)) about = headline(line);
      else if (line.startsWith("#")) about = "";
      return line.replace(
        SESSION_TAG,
        (_, name: string) => `<Session name="${name.trim()}" about="${about}"></Session>`,
      );
    })
    .join("\n");
}

/** The sessions an entry's `<Session name="…"/>` lines name. */
export function sessionNames(item: string): string[] {
  return [...item.matchAll(SESSION_TAG)].map((m) => m[1].trim());
}
