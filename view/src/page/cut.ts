/** Marks the edges where a strip that scrolls sideways cuts its content off (`data-cut` "start", "end" or both), for the fade there. */
export function markCut(list: HTMLElement) {
  const start = list.scrollLeft > 0;
  // Rounding leaves a fraction of a pixel at the end of a strip scrolled all the way
  const end = list.scrollLeft + list.clientWidth < list.scrollWidth - 1;
  const cut = [start ? "start" : "", end ? "end" : ""].filter(Boolean).join(" ");
  if (cut) list.dataset.cut = cut;
  else delete list.dataset.cut;
}
