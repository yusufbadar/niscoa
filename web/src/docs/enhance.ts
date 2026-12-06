/**
 * Small extras for the docs pages. The pages read fully without this script.
 *
 * - The contents rail (80rem and wider) marks the section being read and
 *   keeps that entry in view inside the rail.
 * - The "Contents" link in the header opens the contents it jumps to.
 * - A table or code box that the build marked as able to scroll stays a tab
 *   stop and a named region only while it really scrolls at this width.
 *
 * No animation: the rail moves to its entry in one step.
 */

function trackRail(): void {
  const rail = document.querySelector<HTMLElement>('.docs-toc');
  if (!rail) return;
  const links = new Map<string, HTMLAnchorElement>();
  for (const link of rail.querySelectorAll<HTMLAnchorElement>('a[href^="#"]')) links.set(decodeURIComponent(link.hash.slice(1)), link);
  const headings = [...document.querySelectorAll<HTMLElement>('.docs-prose h2[id], .docs-prose h3[id]')].filter((heading) =>
    links.has(heading.id),
  );
  if (headings.length === 0) return;

  let current: HTMLAnchorElement | null = null;
  let tops: number[] = [];
  let queued = false;

  const measure = () => {
    tops = headings.map((heading) => heading.getBoundingClientRect().top + window.scrollY);
  };

  const update = () => {
    queued = false;
    // Only while the rail shows.
    if (rail.offsetParent === null) return;
    const line = window.scrollY + parseFloat(getComputedStyle(document.documentElement).scrollPaddingTop || '0') + 8;
    // The last heading above the reading line.
    let low = 0;
    let high = tops.length - 1;
    let found = -1;
    while (low <= high) {
      const mid = (low + high) >> 1;
      if ((tops[mid] ?? 0) <= line) {
        found = mid;
        low = mid + 1;
      } else high = mid - 1;
    }
    const next = found === -1 ? null : (links.get(headings[found]?.id ?? '') ?? null);
    if (next === current) return;
    current?.removeAttribute('aria-current');
    current = next;
    if (!current) return;
    current.setAttribute('aria-current', 'location');
    // Keep the entry in view inside the rail without moving the page.
    const box = rail.getBoundingClientRect();
    const item = current.getBoundingClientRect();
    if (item.top < box.top + 24) rail.scrollTop += item.top - box.top - 24;
    else if (item.bottom > box.bottom - 24) rail.scrollTop += item.bottom - box.bottom + 24;
  };

  const queue = () => {
    if (queued) return;
    queued = true;
    requestAnimationFrame(update);
  };

  measure();
  update();
  window.addEventListener('scroll', queue, { passive: true });
  window.addEventListener('resize', () => {
    measure();
    queue();
  });
  // Fonts change line lengths and so the heading positions.
  void document.fonts.ready.then(() => {
    measure();
    queue();
  });
}

function openContentsOnJump(): void {
  const contents = document.querySelector<HTMLDetailsElement>('details#contents');
  if (!contents) return;
  for (const link of document.querySelectorAll<HTMLAnchorElement>('a[href="#contents"]')) {
    link.addEventListener('click', () => {
      contents.open = true;
    });
  }
}

function regionsOnlyWhenScrolling(): void {
  const boxes = [...document.querySelectorAll<HTMLElement>('.docs-table[role="region"], .docs-code[role="region"]')].map((box) => ({
    box,
    label: box.getAttribute('aria-label') ?? '',
  }));
  if (boxes.length === 0) return;
  let queued = false;
  const update = () => {
    queued = false;
    for (const { box, label } of boxes) {
      if (box.scrollWidth > box.clientWidth + 1) {
        box.setAttribute('role', 'region');
        box.setAttribute('aria-label', label);
        box.tabIndex = 0;
      } else {
        box.removeAttribute('role');
        box.removeAttribute('aria-label');
        box.removeAttribute('tabindex');
      }
    }
  };
  update();
  window.addEventListener('resize', () => {
    if (queued) return;
    queued = true;
    requestAnimationFrame(update);
  });
  void document.fonts.ready.then(update);
}

trackRail();
openContentsOnJump();
regionsOnlyWhenScrolling();
