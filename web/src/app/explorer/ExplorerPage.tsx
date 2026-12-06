import { usePageTitle } from '../shell/usePageTitle';

/** Placeholder. Replaced by the devnet block and transaction explorer. */
export default function ExplorerPage() {
  usePageTitle('Explorer');
  return (
    <section className="page">
      <h1 className="page__title">Explorer</h1>
      <p className="page__lede">The explorer is not built yet: devnet blocks and transactions go here.</p>
    </section>
  );
}
