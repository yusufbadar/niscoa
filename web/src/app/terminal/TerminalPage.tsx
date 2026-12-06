import { usePageTitle } from '../shell/usePageTitle';

/** Placeholder. Replaced by the terminal: chart, book, tape, ticket, bottom tabs, market selector, appearance. */
export default function TerminalPage() {
  usePageTitle('Trade');
  return (
    <section className="page">
      <h1 className="page__title">Trade</h1>
      <p className="page__lede">The terminal is not built yet: the chart, order book, trades tape and order ticket for the paper and devnet venues go here.</p>
    </section>
  );
}
