import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { api } from "@/lib/api";
import { topTabs, useDocuments } from "@/lib/documents";
import { navigate } from "@/lib/route";
import { cn } from "@/lib/utils";
import { sessionPath } from "@/screens/Sessions";
import type { Board } from "@/types/Board";
import type { BoardGroup } from "@/types/BoardGroup";
import type { BoardRow } from "@/types/BoardRow";

/** The stages behind the percentage, as ticks on the bar. */
const TICKS = [20, 60, 80, 90];
const STAGES: [number, string][] = [
  [100, "Live and checked"],
  [95, "Deploying"],
  [90, "Merged"],
  [80, "PR open, CI green"],
  [60, "Tests pass locally"],
  [20, "Building"],
  [0, "Planning"],
];
/** A row older than this shows its bar in grey. */
const STALE_MS = 60 * 60_000;

const GROUPS: [BoardGroup, string][] = [
  ["waiting", "Waiting on you"],
  ["working", "Working"],
  ["idle", "Idle in the last 30 minutes"],
];

function stage(p: number): string {
  return STAGES.find(([at]) => p >= at)?.[1] ?? "Planning";
}

/** "updated 3 min ago", "updated just now". */
function updated(iso: string, now: number): string {
  const s = since(iso, now);
  return s === "now" ? "updated just now" : `updated ${s} ago`;
}

/** "14 min", "2 hr": how long since. */
function since(iso: string, now: number): string {
  const mins = Math.max(0, Math.floor((now - new Date(iso).getTime()) / 60_000));
  if (mins < 1) return "now";
  if (mins < 60) return `${mins} min`;
  const hours = Math.floor(mins / 60);
  return hours < 24 ? `${hours} hr` : `${Math.floor(hours / 24)} d`;
}

/** Re-renders every half minute, so "updated 3 min ago" keeps up. */
function useNow(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(t);
  }, []);
  return now;
}

function Dot({ group }: { group: BoardGroup }) {
  return (
    <span
      aria-hidden
      className={cn(
        "mt-[0.45em] size-2 shrink-0 rounded-full",
        group === "waiting" && "bg-danger",
        group === "working" && "bg-busy shadow-[0_0_0_3px_color-mix(in_oklch,var(--color-busy)_18%,transparent)]",
        group === "idle" && "bg-ok",
      )}
    />
  );
}

function Bar({ progress, tone }: { progress: number; tone: "on" | "shipped" | "stale" }) {
  return (
    <div
      role="progressbar"
      aria-valuenow={progress}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-label={`${progress}%: ${stage(progress)}`}
      className="relative h-2 min-w-0 flex-1 overflow-hidden rounded-full bg-paper-3"
    >
      <div
        className={cn(
          "absolute inset-y-0 left-0 rounded-full transition-[width] duration-500 ease-out",
          tone === "on" && "bg-accent",
          tone === "shipped" && "bg-ok",
          tone === "stale" && "bg-rule-strong",
        )}
        style={{ width: `${progress}%` }}
      />
      {TICKS.map((t) => (
        <span key={t} aria-hidden className="absolute inset-y-0 w-px bg-paper" style={{ left: `${t}%` }} />
      ))}
    </div>
  );
}

function Chip({ href, children, title }: { href: string | null; children: React.ReactNode; title?: string }) {
  const cls = "rounded-sm border border-rule-strong px-1.5 py-px font-mono text-xs";
  if (!href)
    return (
      <span className={cn(cls, "text-muted")} title={title}>
        {children}
      </span>
    );
  return (
    <a
      href={href}
      target="_blank"
      rel="noreferrer noopener"
      className={cn(cls, "text-accent hover:border-accent")}
      title={title}
    >
      {children}
    </a>
  );
}

function Row({ r, now, workPath }: { r: BoardRow; now: number; workPath: string | null }) {
  const path = sessionPath(r.node, r.session_id);
  const stale = r.updated_at != null && now - new Date(r.updated_at).getTime() > STALE_MS;
  const shown = r.title ?? r.summary;
  const when =
    r.group === "waiting"
      ? `blocked ${since(r.status_since, now)}`
      : r.ongoing
        ? "ongoing role"
        : r.updated_at
          ? r.group === "idle"
            ? `idle ${since(r.status_since, now)} · ${updated(r.updated_at, now)}`
            : updated(r.updated_at, now)
          : "no report yet";
  const prNumber = r.pr?.split("#").at(-1);
  return (
    <li className="grid gap-x-5 gap-y-2 border-b border-rule py-4 last:border-b-0 sm:grid-cols-[12.5rem_1fr]">
      <div className="min-w-0">
        <a
          href={path}
          onClick={(e) => {
            if (e.metaKey || e.ctrlKey) return;
            e.preventDefault();
            navigate(path);
          }}
          className="group flex items-baseline gap-2"
        >
          <Dot group={r.group} />
          <span className="shrink-0 font-medium text-ink group-hover:underline">
            {r.tab ?? r.session_id.slice(0, 8)}
          </span>
          <span className="min-w-0 truncate font-mono text-xs text-neutral">{r.node}</span>
        </a>
        <p className="pl-4 text-xs text-neutral">{when}</p>
      </div>
      <div className="min-w-0">
        {shown ? (
          <p className={cn("mb-2", r.title ? "text-ink" : "italic text-muted")}>
            {shown}
            {!r.title && <span className="text-neutral not-italic"> (Fleetlayer’s summary)</span>}
          </p>
        ) : (
          <p className="mb-2 text-neutral">Nothing reported yet.</p>
        )}
        {r.title && r.progress != null && !r.ongoing && (
          <div className="flex items-center gap-3">
            <Bar progress={r.progress} tone={r.progress >= 100 ? "shipped" : stale ? "stale" : "on"} />
            <span className="w-10 text-right font-mono text-sm font-semibold text-ink">{r.progress}%</span>
          </div>
        )}
        <div className="mt-2 flex flex-wrap items-center gap-x-3.5 gap-y-1.5 text-xs text-neutral">
          {r.title && r.progress != null && !r.ongoing && (
            <span className="text-muted">
              {stale ? `Stale: last update ${since(r.updated_at!, now)} ago` : stage(r.progress)}
            </span>
          )}
          {!r.title && r.checkin_at && <span>Asked {since(r.checkin_at, now)} ago</span>}
          {r.story && <Chip href={r.story_url}>{r.story}</Chip>}
          {r.pr && (
            <Chip href={r.pr_url} title={r.pr}>
              <span className="text-neutral">PR </span>#{prNumber}
            </Chip>
          )}
          {r.group === "waiting" && workPath && (
            <a
              href={workPath}
              onClick={(e) => {
                if (e.metaKey || e.ctrlKey) return;
                e.preventDefault();
                navigate(workPath);
              }}
              className="text-danger hover:underline"
            >
              Waiting on you: see Work →
            </a>
          )}
        </div>
      </div>
    </li>
  );
}

/** What each agent is working on now and how far along it is, by its own report. */
export function StatusScreen() {
  const now = useNow();
  const board = useQuery({ queryKey: ["board"], queryFn: () => api<Board>("/api/board"), refetchInterval: 60_000 });
  const docs = useDocuments().data;
  const workPath = docs ? (topTabs(docs).find((t) => t.docs.some((d) => d.kind === "work"))?.path ?? null) : null;
  const rows = board.data?.rows ?? [];
  const count = (g: BoardGroup) => rows.filter((r) => r.group === g).length;
  return (
    <main className="mx-auto flex max-w-3xl flex-col px-4 py-6">
      <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
        <h1 className="text-2xl">Status</h1>
        {board.data && rows.length > 0 && (
          <p className="text-xs text-neutral">
            {rows.length} {rows.length === 1 ? "agent" : "agents"} · {count("working")} working
            {count("waiting") > 0 && <> · {count("waiting")} waiting on you</>}
          </p>
        )}
      </div>
      {board.isError && <p className="py-4 text-danger">{board.error.message}</p>}
      {board.data && rows.length === 0 && (
        <p className="py-6 text-muted">No agent is working, or has worked in the last half hour.</p>
      )}
      {GROUPS.map(([g, label]) => {
        const these = rows.filter((r) => r.group === g);
        if (these.length === 0) return null;
        return (
          <section key={g} aria-label={label}>
            <h2 className="mt-5 text-[11px] font-normal uppercase tracking-[0.06em] text-neutral font-sans">{label}</h2>
            <ul>
              {these.map((r) => (
                <Row key={`${r.node}/${r.session_id}`} r={r} now={now} workPath={workPath} />
              ))}
            </ul>
          </section>
        );
      })}
    </main>
  );
}
