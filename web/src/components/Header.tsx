import { ChevronDown } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { cn } from "@/lib/utils";
import { useMailBadges } from "@/screens/Mail";
import type { MailBadges } from "@/types/MailBadges";
import { navigate, usePath } from "@/lib/route";
import { topTabs, useDocuments } from "@/lib/documents";

const LINKS = [
  {
    to: "/",
    label: "Inbox",
    match: (p: string) => p === "/",
  },
  {
    to: "/drafts",
    label: "Drafts",
    match: (p: string) => p.startsWith("/drafts"),
  },
  {
    to: "/sent",
    label: "Sent",
    match: (p: string) => p.startsWith("/sent"),
  },
  {
    to: "/sessions",
    label: "Sessions",
    match: (p: string) => p.startsWith("/sessions"),
  },
  {
    to: "/history",
    label: "History",
    match: (p: string) => p.startsWith("/history"),
  },
  {
    to: "/rules",
    label: "Rules",
    match: (p: string) => p.startsWith("/rules"),
  },
  {
    to: "/settings",
    label: "Settings",
    match: (p: string) => p.startsWith("/settings"),
  },
];

const underline = "underline decoration-accent decoration-2 underline-offset-[6px]";

/** The wordmark at one edge, the screens at the other. */
export function Header() {
  const path = usePath();
  const badges = useMailBadges().data;
  const docs = useDocuments().data;
  // The documents' own top-level tabs (Work...) go right after the Inbox; the Inbox's tab stays the first link. A
  // renamed Inbox tab keeps its name there.
  const tabs = docs ? topTabs(docs) : [];
  const inboxTab = tabs.find((t) => t.path === "/");
  const links = [
    { ...LINKS[0], label: inboxTab?.name ?? LINKS[0].label },
    ...tabs
      .filter((t) => t.path !== "/")
      .map((t) => ({ to: t.path, label: t.name, match: (p: string) => p === t.path || p.startsWith(`${t.path}/`) })),
    { to: "/status", label: "Status", match: (p: string) => p.startsWith("/status") },
    // Every item the reports wait on, as an inbox you open one at a time (in place of the old Threads tab, whose
    // screen is still at /threads for the "threads aren't in the report yet" toast).
    { to: "/focus", label: "Focus", match: (p: string) => p.startsWith("/focus") },
    ...LINKS.slice(1),
  ];
  const qc = useQueryClient();
  const clearBadge = (k: "sent") => qc.setQueryData<MailBadges>(["mail-badges"], (b) => (b ? { ...b, [k]: 0 } : b));
  const counted = links.map((l) => ({
    ...l,
    count: l.to === "/" ? badges?.inbox : l.to === "/drafts" ? badges?.drafts : l.to === "/sent" ? badges?.sent : 0,
    current: l.match(path),
    // Sent's count of new mail goes the moment it's opened, not when the deck answers. (Drafts counts the drafts
    // there are, so it stays.)
    onClick: l.to === "/sent" ? () => clearBadge("sent") : undefined,
  }));
  return (
    // Stays at the top while the page scrolls.
    <header className="sticky top-0 z-20 border-b border-rule bg-paper/95 backdrop-blur-sm">
      <div className="mx-auto flex h-14 max-w-4xl items-center justify-between gap-2 px-4 sm:gap-4">
        <Link to="/" className="flex shrink-0 items-center font-display text-xl font-medium tracking-tight text-ink">
          {/* On a phone the app's icon stands in for the wordmark, leaving the width to the screens. */}
          <img src="/icon.svg" alt="" className="size-7 rounded-md sm:hidden" />
          <span className="max-sm:sr-only">Quietdeck</span>
        </Link>
        <Screens links={counted} />
      </div>
    </header>
  );
}

type Screen = { to: string; label: string; count?: number; current: boolean; onClick?: () => void };

const tab =
  "inline-flex items-center gap-1 rounded-md px-1.5 py-1.5 text-sm whitespace-nowrap text-neutral transition-colors " +
  "duration-(--dur-quick) hover:text-ink sm:px-2.5";
const GAP = 4; // gap-1, between the tabs

function Count({ n }: { n?: number }) {
  if (!n) return null;
  return (
    <span className="min-w-4 rounded-full bg-paper-3 px-1 text-center text-[11px] leading-4 tabular-nums text-muted">
      {n}
    </span>
  );
}

/** What a tab shows: its name, underlined when it's the current screen (the line is under the name only, not its
 * count), then its count. */
function TabFace({ s, chevron }: { s: Pick<Screen, "label" | "count" | "current">; chevron?: boolean }) {
  return (
    <>
      <span className={cn(s.current && underline)}>{s.label}</span>
      <Count n={s.count} />
      {chevron && <ChevronDown aria-hidden className="size-3.5" />}
    </>
  );
}

/**
 * How many tabs stay in the row, and how wide the menu's button is, given `room` and the ruler's widths: each tab's,
 * then the button with each tab's name, then with "More", then the count pill. The fold doesn't depend on which screen
 * is current: the button is as wide as the widest name it could take (any folded tab's, or "More"), with the pill when
 * a folded tab has a count, so the same tabs stay in the row on every screen and only the button's name changes
 * (sc-11481). That width depends on the fold, so each fold is tried with the button it would itself need, from the
 * fullest row down; the first that fits is the answer. Folding one more tab never makes the button narrower, so the
 * answer is stable.
 */
function fit(links: Screen[], room: number, w: number[]): { shown: number; button: number } {
  const n = links.length;
  if (w.length !== 2 * n + 2) return { shown: n, button: 0 };
  const row = (k: number) => w.slice(0, k).reduce((a, b) => a + b, 0) + GAP * Math.max(k - 1, 0);
  if (row(n) <= room) return { shown: n, button: 0 };
  const button = (k: number) => {
    const name = Math.max(w[2 * n], ...w.slice(n + k, 2 * n));
    return links.slice(k).some((l) => l.count) ? name + GAP + w[2 * n + 1] : name;
  };
  let k = n - 1;
  while (k > 0 && row(k) + GAP + button(k) > room) k--;
  return { shown: k, button: button(k) };
}

/**
 * The screens, as many as fit in a row; the rest fold into a menu at the row's end (sc-11481: on a phone History,
 * Rules and Settings sat off the edge of a row that scrolled with nothing to say so). When the current screen is one
 * of the folded ones, the menu's button takes its name, underlined, so the current screen always shows.
 */
function Screens({ links }: { links: Screen[] }) {
  const box = useRef<HTMLDivElement>(null);
  const ruler = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<{ room: number; widths: number[] } | null>(null);
  useLayoutEffect(() => {
    // A new name or count changes the ruler's width, and the window the box's: either measures again.
    const measure = () => {
      if (!box.current || !ruler.current) return;
      const widths = [...ruler.current.children].map((c) => (c as HTMLElement).offsetWidth);
      setSize({ room: box.current.clientWidth, widths });
    };
    measure();
    const watch = new ResizeObserver(measure);
    if (box.current) watch.observe(box.current);
    if (ruler.current) watch.observe(ruler.current);
    return () => watch.disconnect();
  }, []);
  const { shown, button } = size ? fit(links, size.room, size.widths) : { shown: links.length, button: 0 };
  const folded = links.slice(shown);
  const current = folded.find((l) => l.current);
  const foldedCount = folded.reduce((a, l) => a + (l.count ?? 0), 0);
  return (
    <div ref={box} className="relative flex min-w-0 flex-1 justify-end">
      {/* Measures the tabs off-screen, so the row knows how many fit before it paints. */}
      <div ref={ruler} aria-hidden className="invisible absolute top-0 right-0 flex gap-1">
        {links.map((l) => (
          <span key={l.to} className={tab}>
            <TabFace s={l} />
          </span>
        ))}
        {[...links, { to: "more", label: "More" }].map((l) => (
          <span key={`button ${l.to}`} className={tab}>
            <TabFace s={{ label: l.label, current: false }} chevron />
          </span>
        ))}
        {/* The pill at its widest: every tab's count together. */}
        <span className="inline-flex">
          <Count n={links.reduce((a, l) => a + (l.count ?? 0), 0) || 1} />
        </span>
      </div>
      <nav className="flex min-w-0 items-center gap-1" aria-label="Screens">
        {links.slice(0, shown).map((l) => (
          <Link
            key={l.to}
            to={l.to}
            aria-label={l.count ? `${l.label}, ${l.count} new` : l.label}
            aria-current={l.current ? "page" : undefined}
            onClick={l.onClick}
            className={cn(tab, l.current && "text-ink")}
          >
            <TabFace s={l} />
          </Link>
        ))}
        {folded.length > 0 && (
          <DropdownMenu>
            <DropdownMenuTrigger
              aria-label={current ? `More screens, now on ${current.label}` : "More screens"}
              // As wide as its widest name, so the tabs before it don't move between screens.
              style={{ minWidth: button }}
              className={cn(tab, "cursor-pointer justify-end data-[state=open]:text-ink", current && "text-ink")}
            >
              <TabFace s={{ label: current?.label ?? "More", count: foldedCount, current: !!current }} chevron />
            </DropdownMenuTrigger>
            <DropdownMenuContent>
              {folded.map((l) => (
                <DropdownMenuItem key={l.to} asChild>
                  <Link
                    to={l.to}
                    aria-current={l.current ? "page" : undefined}
                    onClick={l.onClick}
                    className={cn("justify-between", l.current ? "text-ink" : "text-muted")}
                  >
                    <TabFace s={l} />
                  </Link>
                </DropdownMenuItem>
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
        )}
      </nav>
    </div>
  );
}

export function Link({ to, className, children, onClick, ...rest }: React.ComponentProps<"a"> & { to: string }) {
  return (
    <a
      href={to}
      className={className}
      onClick={(e) => {
        onClick?.(e);
        if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
        e.preventDefault();
        navigate(to);
      }}
      {...rest}
    >
      {children}
    </a>
  );
}
