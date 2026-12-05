import { useQueries, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, Check, ChevronDown, ChevronUp, Loader2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Link } from "@/components/Header";
import { changedKeys, ReportBody } from "@/components/Report";
import { api, query } from "@/lib/api";
import { useDocuments } from "@/lib/documents";
import { type ReportItem, reportItems } from "@/lib/items";
import { notify } from "@/lib/notes";
import { navigate, usePath } from "@/lib/route";
import { cn } from "@/lib/utils";
import { cardsById, decisionFor } from "@/screens/Inbox";
import type { Approving } from "@/types/Approving";
import type { Card } from "@/types/Card";
import type { Document } from "@/types/Document";
import type { Inbox } from "@/types/Inbox";
import type { Report } from "@/types/Report";

// Focus: every item the agents' reports wait on, as an inbox (a list you open one at a time), and each item on its own
// with keys to answer it and go on to the next. The same reports, cards and answers as the Inbox and Work pages: it's
// another way to read them, not another copy (Nathan, 30 Nov 2026, after Savannah Feder's Dream: "a proper inbox
// view where you click each item to open it").

type Status = "needs" | "working" | "done";

/** Where an item comes from, as the header names it: the tab ("Inbox", "Work"), with the document when it has its own
 * name ("Work · DocSpring"). */
function placeOf(doc: Document): string {
  return doc.name && doc.name !== doc.tab && doc.slug !== "inbox" && Number(doc.id) !== 1
    ? `${doc.tab} · ${doc.name}`
    : doc.tab;
}

type Entry = {
  doc: Document;
  inbox: Inbox;
  item: ReportItem;
  status: Status;
  /** Its place across every document's items, for "2 of 7". */
  path: string;
};

const FINISHED = new Set(["done", "automatic", "handled_elsewhere", "later"]);
const WORKING = new Set(["approved", "executing", "handed_off", "revising"]);

function statusOf(item: ReportItem, inbox: Inbox, approved: Set<number>): Status {
  const byId = cardsById(inbox);
  const finished = new Set(inbox.finished_cards.map(Number));
  const answers = inbox.report?.answers ?? [];
  const openAsk = item.asks.some((a) => !answers.some((x) => x.control === a && x.kind === "choice"));
  const states = item.cards.map((id) => (finished.has(id) ? "done" : (byId.get(id)?.state ?? "done")));
  if (openAsk || states.some((s) => s === "open" || s === "failed")) {
    // Approved here a moment ago, before the deck's answer: already on its way.
    if (!openAsk && item.cards.every((id) => approved.has(id))) return "working";
    return "needs";
  }
  if (item.cards.length === 0 && item.asks.length === 0) return "needs";
  if (states.some((s) => WORKING.has(s))) return "working";
  return states.every((s) => FINISHED.has(s)) ? "done" : "needs";
}

/** The documents' inboxes, under the same keys as the Inbox and Work pages, so one event refreshes both. */
function useEntries(approved: Set<number>): { entries: Entry[]; loading: boolean } {
  const docs = useDocuments().data ?? [];
  const results = useQueries({
    queries: docs.map((d) => {
      const slug = Number(d.id) !== 1 ? d.slug : undefined;
      return {
        queryKey: ["inbox", null, slug ?? null],
        queryFn: () => api<Inbox>(`/api/inbox${query({ doc: slug })}`),
      };
    }),
  });
  const entries: Entry[] = [];
  docs.forEach((doc, i) => {
    const inbox = results[i]?.data;
    if (!inbox?.report) return;
    for (const item of reportItems(inbox.report.markdown)) {
      entries.push({
        doc,
        inbox,
        item,
        status: statusOf(item, inbox, approved),
        path: `/focus/${doc.slug}/${encodeURIComponent(item.key)}`,
      });
    }
  });
  return { entries, loading: docs.length === 0 || results.some((r) => r.isPending) };
}

const TABS: { id: Status; label: string }[] = [
  { id: "needs", label: "Needs you" },
  { id: "working", label: "In progress" },
  { id: "done", label: "Done" },
];

function typing(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  return (
    !!t && (t.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(t.tagName) || !!t.closest("[role=menu]"))
  );
}

function useKeys(handler: (e: KeyboardEvent) => void) {
  const ref = useRef(handler);
  ref.current = handler;
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey || typing(e)) return;
      ref.current(e);
    };
    window.addEventListener("keydown", on);
    return () => window.removeEventListener("keydown", on);
  }, []);
}

export function FocusScreen() {
  const path = usePath();
  const [approved, setApproved] = useState<Set<number>>(() => new Set());
  const { entries, loading } = useEntries(approved);
  const qc = useQueryClient();
  const [done, setDone] = useState<Done | null>(null);
  useEffect(() => {
    if (!done) return;
    const t = window.setTimeout(() => setDone(null), Math.max(0, done.until - Date.now()));
    return () => window.clearTimeout(t);
  }, [done]);
  const undo = async () => {
    if (!done?.batch) return;
    const { batch, cards, path: back } = done;
    setDone(null);
    try {
      await api("/api/decisions/undo", { method: "POST", body: { batch } });
    } catch (e) {
      notify((e as Error).message, { error: true });
    }
    setApproved((prev) => new Set([...prev].filter((id) => !cards.includes(id))));
    await qc.invalidateQueries({ queryKey: ["inbox"] });
    navigate(back);
  };
  const toast = done && (
    <div className="pointer-events-none fixed inset-x-0 bottom-20 z-30 flex justify-center px-4">
      <div
        role="status"
        className="arrive pointer-events-auto flex min-w-0 items-center gap-3 rounded-full border border-rule bg-paper-2 py-1.5 pr-1.5 pl-4 text-sm shadow-lg shadow-black/10"
      >
        <Check className="size-4 shrink-0 text-ok" aria-hidden />
        <span className="min-w-0 truncate text-ink">{done.label}</span>
        {done.batch && (
          <button
            type="button"
            onClick={() => void undo()}
            className="flex shrink-0 items-center gap-1.5 rounded-full px-2.5 py-1 text-muted hover:bg-paper-3 hover:text-ink"
          >
            <Kbd>Z</Kbd> Undo
          </button>
        )}
      </div>
    </div>
  );
  const [, , slug, key] = path.split("/").map(decodeURIComponent);
  if (slug && key) {
    const at = entries.findIndex((e) => e.doc.slug === slug && e.item.key === key);
    if (at === -1)
      return (
        <main className="mx-auto w-full max-w-3xl px-4 pt-16 text-center sm:px-6">
          {!loading && (
            <>
              <p className="font-display text-2xl text-neutral">That item has gone from its report.</p>
              <p className="mt-4">
                <Link to="/focus" className="text-accent hover:underline">
                  Back to Focus
                </Link>
              </p>
            </>
          )}
        </main>
      );
    return (
      <>
        <ItemView
          key={entries[at].path}
          entries={entries}
          at={at}
          approved={approved}
          setApproved={setApproved}
          setDone={setDone}
          undo={undo}
        />
        {toast}
      </>
    );
  }
  return (
    <>
      <ListView entries={entries} loading={loading} undo={undo} />
      {toast}
    </>
  );
}

const TAB_KEY = "quietdeck.focus.tab";

function ListView({ entries, loading, undo }: { entries: Entry[]; loading: boolean; undo: () => Promise<void> }) {
  const [tab, setTabState] = useState<Status>(() => {
    try {
      const t = sessionStorage.getItem(TAB_KEY);
      return t === "working" || t === "done" ? t : "needs";
    } catch {
      return "needs";
    }
  });
  const setTab = (t: Status) => {
    setTabState(t);
    setSelected(0);
    try {
      sessionStorage.setItem(TAB_KEY, t);
    } catch {
      // Private windows: it still switches.
    }
  };
  const shown = entries.filter((e) => e.status === tab);
  const [selected, setSelected] = useState(0);
  const sel = Math.min(selected, Math.max(0, shown.length - 1));
  useKeys((e) => {
    if (e.key === "j" || e.key === "ArrowDown") setSelected(Math.min(sel + 1, shown.length - 1));
    else if (e.key === "k" || e.key === "ArrowUp") setSelected(Math.max(sel - 1, 0));
    else if ((e.key === "Enter" || e.key === "o") && shown[sel]) navigate(shown[sel].path);
    else if (e.key === "1" || e.key === "2" || e.key === "3") setTab(TABS[Number(e.key) - 1].id);
    else if (e.key === "z") void undo();
    else return;
    e.preventDefault();
  });
  return (
    <main className="mx-auto w-full max-w-4xl px-4 pt-10 pb-20 sm:px-8">
      <div className="flex items-end justify-between gap-4">
        <h1 className="font-display text-[2rem] leading-none tracking-tight">Focus</h1>
        <p className="hidden text-sm text-neutral sm:block">
          <Kbd>J</Kbd> <Kbd>K</Kbd> to move, <Kbd>↵</Kbd> to open
        </p>
      </div>
      <div role="tablist" aria-label="Items" className="mt-8 flex gap-6 border-b border-rule">
        {TABS.map((t, i) => {
          const n = entries.filter((e) => e.status === t.id).length;
          return (
            <button
              key={t.id}
              type="button"
              role="tab"
              aria-selected={tab === t.id}
              title={`${t.label} (${i + 1})`}
              onClick={() => setTab(t.id)}
              className={cn(
                "-mb-px border-b-2 pb-3 text-sm transition-colors duration-(--dur-quick)",
                tab === t.id ? "border-accent text-ink" : "border-transparent text-neutral hover:text-ink",
              )}
            >
              {t.label}
              {n > 0 && <span className="ml-1.5 tabular-nums text-neutral">{n}</span>}
            </button>
          );
        })}
      </div>
      {shown.length > 0 ? (
        <ul className="mt-2">
          {shown.map((e, i) => (
            <li key={e.path}>
              <Link
                to={e.path}
                onMouseEnter={() => setSelected(i)}
                aria-current={i === sel ? "true" : undefined}
                className={cn(
                  "group -mx-3 flex items-center gap-4 rounded-lg px-3 py-3.5 transition-colors duration-(--dur-quick)",
                  i === sel ? "bg-paper-2" : "hover:bg-paper-2",
                )}
              >
                <StatusMark status={e.status} />
                <span className="w-20 shrink-0 truncate text-sm text-neutral max-sm:hidden">{placeOf(e.doc)}</span>
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-ink">
                    <span className="font-medium">{e.item.title}</span>
                    {e.item.preview && <span className="text-neutral"> {e.item.preview}</span>}
                  </span>
                  <span className="mt-0.5 block truncate text-xs text-neutral sm:hidden">{placeOf(e.doc)}</span>
                </span>
              </Link>
            </li>
          ))}
        </ul>
      ) : (
        !loading && (
          <div className="py-28 text-center">
            <p className="font-display text-2xl text-ink">
              {tab === "needs"
                ? "Nothing needs you."
                : tab === "working"
                  ? "Nothing in progress."
                  : "Nothing done yet."}
            </p>
            {tab === "needs" && <p className="mt-3 text-neutral">Your agents will put anything that needs you here.</p>}
          </div>
        )
      )}
    </main>
  );
}

function StatusMark({ status }: { status: Status }) {
  if (status === "done")
    return (
      <span className="flex size-5 shrink-0 items-center justify-center text-ok" role="img" aria-label="Done">
        <Check className="size-4" aria-hidden />
      </span>
    );
  if (status === "working")
    return (
      <span
        className="flex size-5 shrink-0 items-center justify-center text-accent"
        role="img"
        aria-label="In progress"
      >
        <Loader2 className="size-4 animate-spin" aria-hidden />
      </span>
    );
  return (
    <span className="flex size-5 shrink-0 items-center justify-center" role="img" aria-label="Needs you">
      <span className="size-2 rounded-full bg-accent" />
    </span>
  );
}

function Kbd({ children }: { children: React.ReactNode }) {
  return (
    <kbd className="hidden sm:inline-flex min-w-5 items-center justify-center rounded border border-rule bg-paper-2 px-1 font-sans text-[11px] leading-5 text-muted">
      {children}
    </kbd>
  );
}

/** The first question's options in an item (`options="Go|Hold"`), for the number keys. */
function askOptions(item: ReportItem): { id: string; about: string; options: string[] } | null {
  const m = /<Ask\b([^>]*)>([^<]*)<\/Ask>/.exec(item.body);
  if (!m) return null;
  const id = /\bid="([^"]*)"/.exec(m[1])?.[1];
  const options = /\boptions="([^"]*)"/.exec(m[1])?.[1];
  if (!id || !options) return null;
  return {
    id,
    about: (m[2] ?? "").trim(),
    options: options
      .split("|")
      .map((o) => o.trim())
      .filter(Boolean),
  };
}

/** What was just answered, for the toast: Undo puts an approval back while the deck still holds it. */
type Done = { label: string; batch?: string; until: number; path: string; cards: number[] };

function ItemView({
  entries,
  at,
  approved,
  setApproved,
  setDone,
  undo,
}: {
  entries: Entry[];
  at: number;
  approved: Set<number>;
  setApproved: React.Dispatch<React.SetStateAction<Set<number>>>;
  setDone: (d: Done | null) => void;
  undo: () => Promise<void>;
}) {
  const { doc, inbox, item, status } = entries[at];
  // Every entry comes from a document with a report (useEntries).
  const report = inbox.report as Report;
  const qc = useQueryClient();
  const byId = useMemo(() => cardsById(inbox), [inbox]);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const changed = changedKeys(report);
  for (const [k, t] of Object.entries(drafts)) if (t.trim()) changed.add(k);
  const open = (id: number) => {
    const s = byId.get(id)?.state;
    return s === "open" || s === "handed_off";
  };
  const approvable = item.cards.filter((id) => open(id) && !approved.has(id));
  const blocked = item.defaults.some((k) => changed.has(k));
  const ask = askOptions(item);
  const nextNeeding = () => {
    const after = [...entries.slice(at + 1), ...entries.slice(0, at)].find((e) => e.status === "needs");
    return after?.path ?? "/focus";
  };
  const goNext = () => window.setTimeout(() => navigate(nextNeeding(), { replace: false }), 220);

  const approveOne = async (ids: number[]): Promise<Approving | null> => {
    const cards = ids.flatMap((id) => {
      const c: Card | undefined = byId.get(id);
      return c && (c.state === "open" || c.state === "handed_off") ? [decisionFor(c)] : [];
    });
    if (cards.length === 0) return null;
    const a = await api<Approving>("/api/decisions/approve-all", {
      method: "POST",
      body: { cards, timeline: [], single: true, on_screen: ids },
    });
    const taken = a.cards.map(Number);
    setApproved((prev) => new Set([...prev, ...taken]));
    if (a.skipped.length > 0) {
      const reasons = a.skipped.map((s) => s.reason).filter((r, i, all) => all.indexOf(r) === i);
      notify(`Left alone: ${reasons.join("; ")}`, { ms: 8000 });
    }
    await qc.invalidateQueries({ queryKey: ["inbox"] });
    return a.cards.length > 0 ? a : null;
  };
  const undoBatch = async (batch: string) => {
    await api("/api/decisions/undo", { method: "POST", body: { batch } });
    await qc.invalidateQueries({ queryKey: ["inbox"] });
  };

  const approve = async () => {
    if (busy || blocked || approvable.length === 0) return;
    setBusy(true);
    try {
      const label = /<Default\b[^>]*>([^<]*)<\/Default>/.exec(item.body)?.[1]?.trim() ?? "Approved";
      const a = await approveOne(approvable);
      if (a) {
        setDone({
          label: `${label}: ${item.title}`,
          batch: a.batch,
          until: new Date(a.release_at).getTime(),
          path: entries[at].path,
          cards: a.cards.map(Number),
        });
        goNext();
      }
    } catch (e) {
      notify((e as Error).message, { error: true });
    } finally {
      setBusy(false);
    }
  };
  const answer = async (value: string) => {
    if (!ask || busy) return;
    setBusy(true);
    try {
      await api("/api/report/answers", {
        method: "POST",
        body: {
          report_id: report.id,
          report_version: report.version,
          control: ask.id,
          kind: "choice",
          about: ask.about,
          value,
        },
      });
      await qc.invalidateQueries({ queryKey: ["inbox"] });
      setDone({ label: `${value}: ${item.title}`, until: Date.now() + 4000, path: entries[at].path, cards: [] });
      goNext();
    } catch (e) {
      notify((e as Error).message, { error: true });
    } finally {
      setBusy(false);
    }
  };
  const prev = entries[at - 1]?.path;
  const next = entries[at + 1]?.path;

  useKeys((e) => {
    if (e.key === "j" || e.key === "ArrowDown") {
      if (next) navigate(next);
    } else if (e.key === "k" || e.key === "ArrowUp") {
      if (prev) navigate(prev);
    } else if (e.key === "Escape") navigate("/focus");
    else if (e.key === "Enter" || e.key === "e") void approve();
    else if (e.key === "z") void undo();
    else if (ask && /^[1-9]$/.test(e.key) && ask.options[Number(e.key) - 1])
      void answer(ask.options[Number(e.key) - 1]);
    else return;
    e.preventDefault();
  });

  const section = [placeOf(doc), ...item.section.filter((s) => s !== doc.tab && s !== doc.name)];
  return (
    <main className="mx-auto w-full max-w-3xl px-4 pt-5 pb-32 sm:px-8">
      <div className="flex items-center gap-3">
        <Link
          to="/focus"
          aria-label="Back to Focus"
          title="Back (Esc)"
          className="-ml-2 flex size-8 items-center justify-center rounded-md text-neutral hover:bg-paper-2 hover:text-ink"
        >
          <ArrowLeft className="size-4" aria-hidden />
        </Link>
        <nav
          aria-label="Where it is"
          className="min-w-0 flex-1 truncate font-mono text-[11px] tracking-[0.08em] text-neutral uppercase"
        >
          {section.join(" / ")}
        </nav>
        <span className="text-sm tabular-nums text-neutral">
          {at + 1} of {entries.length}
        </span>
        <span className="flex">
          <NavButton to={prev} label="Previous (K)">
            <ChevronUp className="size-4" aria-hidden />
          </NavButton>
          <NavButton to={next} label="Next (J)">
            <ChevronDown className="size-4" aria-hidden />
          </NavButton>
        </span>
      </div>

      <h1
        className={cn(
          "mt-12 font-display leading-[1.15] tracking-tight text-ink",
          item.title.length > 48 ? "text-[1.625rem] sm:text-[2rem]" : "text-[2.125rem] sm:text-[2.5rem]",
        )}
      >
        {/* "sc-7951" and "PR 1381" stay on one line. */}
        {item.title.replace(/\b([A-Za-z]+)-(\d+)\b/g, "$1\u2011$2").replace(/\b([A-Z]{2,}) (\d+)\b/g, "$1\u00a0$2")}
      </h1>
      <div className="mt-4 flex flex-wrap items-center gap-2 text-sm">
        <span className="rounded-full border border-rule px-2.5 py-0.5 text-neutral">{placeOf(doc)}</span>
        <span
          className={cn(
            "rounded-full px-2.5 py-0.5",
            status === "needs"
              ? "bg-accent/12 text-accent"
              : status === "working"
                ? "bg-paper-3 text-muted"
                : "bg-ok/12 text-ok",
          )}
        >
          {status === "needs"
            ? ask
              ? "Needs your decision"
              : "Needs you"
            : status === "working"
              ? "In progress"
              : "Done"}
        </span>
      </div>

      <div className="focus-item mt-10">
        <ReportBody
          report={report}
          cards={byId}
          drafts={drafts}
          setDraft={(k, t) => setDrafts((all) => ({ ...all, [k]: t }))}
          approved={approved}
          approveOne={approveOne}
          undoBatch={undoBatch}
          changed={changed}
          finished={new Set(inbox.finished_cards.map(Number))}
          doc={doc}
          only={item.body}
        />
      </div>

      <div className="pointer-events-none fixed inset-x-0 bottom-5 z-20 hidden justify-center sm:flex">
        <div className="pointer-events-auto flex items-center gap-4 rounded-full border border-rule bg-paper/90 px-4 py-2 text-xs text-neutral shadow-lg shadow-black/5 backdrop-blur-sm">
          {ask ? (
            <span>
              {ask.options.slice(0, 3).map((o, i) => (
                <span key={o} className="mr-3">
                  <Kbd>{i + 1}</Kbd> {o}
                </span>
              ))}
            </span>
          ) : (
            approvable.length > 0 && (
              <span>
                <Kbd>↵</Kbd> Approve
              </span>
            )
          )}
          <span>
            <Kbd>J</Kbd> <Kbd>K</Kbd> Next, previous
          </span>
          <span>
            <Kbd>Esc</Kbd> All items
          </span>
        </div>
      </div>
    </main>
  );
}

function NavButton({ to, label, children }: { to?: string; label: string; children: React.ReactNode }) {
  if (!to)
    return (
      <span aria-hidden className="flex size-8 items-center justify-center text-rule-strong">
        {children}
      </span>
    );
  return (
    <Link
      to={to}
      aria-label={label}
      title={label}
      className="flex size-8 items-center justify-center rounded-md text-neutral hover:bg-paper-2 hover:text-ink"
    >
      {children}
    </Link>
  );
}
