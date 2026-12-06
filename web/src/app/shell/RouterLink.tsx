import type { ComponentPropsWithRef } from 'react';
import { Link } from 'react-router';

type RouterLinkProps = ComponentPropsWithRef<'a'> & {
  /** Astryx passes the destination as both `href` and `to`. */
  to?: string;
};

/** `https:`, `mailto:`, protocol-relative `//host` and in-page `#anchor` links leave the router alone. */
const NOT_A_ROUTE = /^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i;

/**
 * The link component given to Astryx through `LinkProvider`, so `<Button href="/wallet">`
 * and `<Link href="/wallet">` navigate inside the app without a page load.
 *
 * Paths are app routes, relative to /app (so "/wallet" is /app/wallet). To leave
 * the app for the landing page, use a plain `<a href="/">`.
 */
export function RouterLink({ href, to, ...rest }: RouterLinkProps) {
  const destination = to ?? href ?? '';
  if (destination === '' || NOT_A_ROUTE.test(destination)) {
    return <a href={destination} {...rest} />;
  }
  return <Link to={destination} {...rest} />;
}
