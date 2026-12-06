/**
 * Site-wide constants. Imported by the landing page, the app and vite.config.ts.
 * In the HTML entries the same values are available as %REPO_URL%, %DOCS_URL%
 * and %NETWORK_NAME% (replaced by the `site-config-html` plugin in vite.config.ts).
 */

/** Source repository. */
export const REPO_URL = 'https://github.com/yusufbadar/niscoa';

/** Base URL of the niscoa-node API. '' means same origin; the dev server proxies /v1. */
export const NODE_URL = '';

/** Network shown in the interface. The only network that exists is the devnet. */
export const NETWORK_NAME = 'devnet';

/** The docs pages, built from the repository's documents (web/src/docs/). */
export const DOCS_URL = '/docs/';
