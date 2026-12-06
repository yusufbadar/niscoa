import { usePageTitle } from '../shell/usePageTitle';

/** Placeholder. Replaced by the wallet: unlock, backup, balances, send, keys. */
export default function WalletPage() {
  usePageTitle('Wallet');
  return (
    <section className="page">
      <h1 className="page__title">Wallet</h1>
      <p className="page__lede">The wallet is not built yet.</p>
    </section>
  );
}
