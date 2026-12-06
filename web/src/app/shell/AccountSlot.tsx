import { Button } from '@astryxdesign/core/Button';
import { useLocation } from 'react-router';

import { WALLET_ROUTES } from '../wallet/routes';

/** The account entry screen and the two steps it leads to already offer the way in. */
const CREATE_FLOW: ReadonlySet<string> = new Set(Object.values(WALLET_ROUTES));

/**
 * The right end of the top bar. With no account on this device it offers to
 * create one, except on the screens that already do. The wallet work replaces
 * this with the account's address and menu.
 */
export function AccountSlot() {
  const { pathname } = useLocation();
  if (CREATE_FLOW.has(pathname.replace(/\/+$/, ''))) return null;
  return (
    <div className="shell-account">
      <Button label="Create account" variant="primary" size="sm" href={WALLET_ROUTES.entry} />
    </div>
  );
}
