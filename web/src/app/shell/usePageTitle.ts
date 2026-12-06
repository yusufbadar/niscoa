import { useEffect } from 'react';

const SITE = 'Niscoa';

/** Sets the browser tab title to "<page> | Niscoa" while the page is mounted. */
export function usePageTitle(page: string): void {
  useEffect(() => {
    document.title = page ? `${page} | ${SITE}` : SITE;
    return () => {
      document.title = SITE;
    };
  }, [page]);
}
