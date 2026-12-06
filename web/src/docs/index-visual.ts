/**
 * The docs index's one moving thing: FluxLines in a small tile beside the
 * title (template.ts), mounted by the landing page's island loader. The tile
 * shows from 64rem. Below that this script loads nothing more: the loader,
 * React and FluxLines are fetched only once the window is that wide. The tile
 * is decorative (aria-hidden) and the page reads fully without it. If it
 * cannot start, it ends as fallback and collapses, leaving the title alone
 * (docs.css, checked by scripts/check-docs-tile.mjs).
 */
const WIDE = '(min-width: 64rem)';

function start(): void {
  const head = document.querySelector('.docs-index__head');
  if (!head) return;
  void import('../landing/islands').then(
    ({ mountDeclaredIslands }) => mountDeclaredIslands(head),
    () => {
      // The loader did not arrive: the tile settles as fallback, so it collapses (docs.css).
      for (const tile of head.querySelectorAll<HTMLElement>('[data-island-name]')) {
        tile.dataset.island = 'fallback';
        tile.dataset.islandReason = 'error';
      }
    },
  );
}

const query = window.matchMedia(WIDE);
if (query.matches) {
  start();
} else {
  const onChange = (event: MediaQueryListEvent): void => {
    if (!event.matches) return;
    query.removeEventListener('change', onChange);
    start();
  };
  query.addEventListener('change', onChange);
}
