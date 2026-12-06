import { isRouteErrorResponse, useRouteError } from 'react-router';

/** Shown in place of the app when a route throws, for example when a page chunk fails to load. */
export function RouteError() {
  const error = useRouteError();
  const detail = isRouteErrorResponse(error)
    ? `${error.status} ${error.statusText}`
    : error instanceof Error
      ? error.message
      : 'Unknown error';

  return (
    <div className="shell-error" role="alert">
      <h1 className="page__title">Something went wrong</h1>
      <p className="page__lede">
        This page could not be shown. Reload to try again; if the app was just updated, a reload fetches the new
        version.
      </p>
      <p className="page__detail mono">{detail}</p>
      <p>
        <a className="page__link" href={window.location.href}>
          Reload
        </a>
      </p>
    </div>
  );
}
