/** The cards whose default box (`data-card-ids`) is at least partly in the viewport now. Approve All sends them, so a
 * change he could see settles in a second rather than five (Nathan, 3 Dec 2026). */
export function cardsOnScreen(): number[] {
  const ids = new Set<number>();
  const h = window.innerHeight;
  const w = window.innerWidth;
  for (const el of document.querySelectorAll<HTMLElement>("[data-card-ids]")) {
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0 || r.bottom <= 0 || r.top >= h || r.right <= 0 || r.left >= w) continue;
    for (const id of (el.dataset.cardIds ?? "").split(/\s+/)) {
      const n = Number(id);
      if (id && Number.isFinite(n)) ids.add(n);
    }
  }
  return [...ids];
}
