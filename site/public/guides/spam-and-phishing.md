# Real mail out of spam, fake mail out of your inbox

Gmail's spam filter gets it wrong in both directions: a supplier's invoice lands in spam, and a convincing fake invoice
lands in your inbox. The triage agent reads what lands in spam as well as your inbox, so it can catch both.

For each email it checks:

- **Who sent it.**
- **Whether DKIM and SPF pass**, so the message really comes from the domain it claims.
- **The domain, letter by letter.** `ledgerIine.com` with a capital I where the l should be looks right at a glance,
  and is someone else's domain.

What happens next depends on what it finds:

- **Obvious spam stays where it is.**
- **Real mail in spam comes to the report** with Mark as not spam as its default: an invoice from a supplier you pay
  every month, with DKIM and SPF passing.
- **Likely phishing goes to the top of the report**, with what gave it away (the lookalike domain, the failing check), and Move to spam as its default. Nothing in it is passed to another agent: a forged email
  never becomes work for a session that could act on it.

As with everything on the report, nothing moves until you approve it. How the agent treats mail from strangers, and
what it may do with it: [Untrusted mail, one command](https://quietdeck.ai/guides/headless-agent-one-cli.md) and
[Quietdeck solo and your security](https://quietdeck.ai/solo-security.md).
