import { Link } from 'react-router';

import { usePageTitle } from '../shell/usePageTitle';
import { WALLET_ROUTES } from './routes';

type WalletStep = 'new' | 'restore';

const STEPS: Record<WalletStep, { title: string; lede: string }> = {
  new: {
    title: 'Create a new account',
    lede: 'This step is not built yet.',
  },
  restore: {
    title: 'Restore from a recovery phrase',
    lede: 'This step is not built yet.',
  },
};

/**
 * Placeholder for the wallet steps behind the account entry screen, in the
 * scaffold's placeholder style. Replaced by the create and restore flows.
 */
export default function WalletStepPage({ step }: { step: WalletStep }) {
  const { title, lede } = STEPS[step];
  usePageTitle(title);
  return (
    <section className="page">
      <h1 className="page__title">{title}</h1>
      <p className="page__lede">{lede}</p>
      <p className="page__lede">
        <Link className="page__link" to={WALLET_ROUTES.entry}>
          Back
        </Link>
      </p>
    </section>
  );
}
