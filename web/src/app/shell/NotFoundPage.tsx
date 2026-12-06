import { Link } from 'react-router';
import { usePageTitle } from './usePageTitle';

export default function NotFoundPage() {
  usePageTitle('Page not found');
  return (
    <section className="page">
      <h1 className="page__title">Page not found</h1>
      <p className="page__lede">
        There is nothing at this address.{' '}
        <Link className="page__link" to="/trade">
          Go to the terminal
        </Link>
        .
      </p>
    </section>
  );
}
