import { usePageTitle } from '../shell/usePageTitle';

/** Placeholder. Replaced by the wallet-link flow (PROTOCOL.md section 9). */
export default function PortPage() {
  usePageTitle('Port');
  return (
    <section className="page">
      <h1 className="page__title">Port</h1>
      <p className="page__lede">Porting is not built yet: linking an existing Bitcoin, Ethereum or Solana wallet to your Niscoa account goes here.</p>
    </section>
  );
}
