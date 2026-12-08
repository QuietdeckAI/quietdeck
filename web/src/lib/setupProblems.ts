/**
 * Quietdeck solo's health problems (`/api/solo/health`), as the deck words them, turned into one short line for the
 * Inbox's sticky toast: what's wrong in the reader's words, and the command to run or the page that says how. The
 * raw text stays for the toast's Details (sc-11181: gog's whole multi-line error covered the report).
 */
export type SetupProblem = {
  /** The problem, as one sentence. */
  text: string;
  /** What to run on the machine, shown as code after "Run". */
  command?: string;
  /** What follows the command, when it isn't the end of the sentence. */
  after?: string;
  /** Instead of a command: where the docs say how. */
  link?: { label: string; href: string };
  /** The raw problem, for Details. */
  raw: string;
};

const SOLO_DOCS = "https://quietdeck.ai/docs/solo/";
const STATUS = "quietdeck-solo status";

/** The command in a message's first pair of backticks: the runner's errors name the fix that way. */
function backticked(raw: string): string | undefined {
  return /`([^`\n]+)`/.exec(raw)?.[1];
}

/** The first line, trimmed and cut to a sentence's length: the fallback for a problem nothing here knows. */
function firstLine(raw: string): string {
  const line = raw.trim().split("\n")[0].trim();
  return line.length > 120 ? `${line.slice(0, 119).trimEnd()}…` : line;
}

type Rule = { test: RegExp; make: (m: RegExpExecArray, raw: string) => Omit<SetupProblem, "raw"> };

// Most specific first: a mail error can carry gog's OAuth message inside a "gog … failed" wrapper.
const RULES: Rule[] = [
  {
    test: /OAuth client credentials missing|credentials\.json/i,
    make: () => ({
      text: "Gmail isn't connected yet.",
      link: { label: "Set it up", href: `${SOLO_DOCS}#sign-gog-in-to-your-mail` },
    }),
  },
  {
    test: /gog isn't signed in to (\S+)/,
    make: (m, raw) => ({
      text: `Gmail isn't connected for ${m[1]}.`,
      command: backticked(raw) ?? `gog auth add ${m[1]} --services gmail`,
    }),
  },
  {
    test: /gog\S* isn't installed or isn't on PATH/,
    make: () => ({ text: "gog isn't installed.", link: { label: "Install it", href: `${SOLO_DOCS}#what-you-need` } }),
  },
  {
    test: /isn't installed or isn't on PATH \(set runner\.agent/,
    make: () => ({
      text: "Claude Code isn't installed.",
      link: { label: "Install it", href: `${SOLO_DOCS}#what-you-need` },
    }),
  },
  {
    test: /Agent's last turn failed.*(\/login|not logged in|invalid api key|authentication)/is,
    make: () => ({ text: "Claude Code isn't signed in.", command: "claude", after: " and sign in." }),
  },
  {
    test: /^The runner hasn't reported/,
    make: () => ({ text: "Quietdeck hasn't started reading your mail.", command: STATUS }),
  },
  {
    test: /^The runner last reported (\d+) minutes ago/,
    make: (m) => ({ text: `Quietdeck stopped reading your mail ${m[1]} minutes ago.`, command: STATUS }),
  },
  {
    test: /^Mail last read (\d+) minutes ago/,
    make: (m) => ({ text: `Mail hasn't been read for ${m[1]} minutes.`, command: STATUS }),
  },
  { test: /^Agent's last turn failed/, make: () => ({ text: "The agent's last turn failed.", command: STATUS }) },
  { test: /^Can't check the runner/, make: () => ({ text: "Can't reach your deck." }) },
];

export function setupProblem(raw: string): SetupProblem {
  for (const r of RULES) {
    const m = r.test.exec(raw);
    if (m) return { ...r.make(m, raw), raw };
  }
  return { text: firstLine(raw), raw };
}
