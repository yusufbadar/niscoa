import { lazy } from 'react';
import { createBrowserRouter, Navigate, type RouteObject } from 'react-router';

import { AppShell } from './shell/AppShell';
import { RouteError } from './shell/RouteError';

/** The app is served under /app/ (app/index.html); route paths are relative to it. */
export const APP_BASENAME = '/app';

// Each page is its own chunk, loaded when its route is first opened.
const TerminalPage = lazy(() => import('./terminal/TerminalPage'));
const WalletPage = lazy(() => import('./wallet/WalletPage'));
const CreateAccountPage = lazy(() => import('./wallet/CreateAccountPage'));
const WalletStepPage = lazy(() => import('./wallet/WalletStepPage'));
const PortPage = lazy(() => import('./port/PortPage'));
const ExplorerPage = lazy(() => import('./explorer/ExplorerPage'));
const NotFoundPage = lazy(() => import('./shell/NotFoundPage'));

export const routes: RouteObject[] = [
  {
    path: '/',
    element: <AppShell />,
    errorElement: <RouteError />,
    children: [
      { index: true, element: <Navigate to="/trade" replace /> },
      { path: 'trade', element: <TerminalPage /> },
      { path: 'wallet', element: <WalletPage /> },
      // The account entry screen and the two steps it leads to (wallet/routes.ts).
      { path: 'wallet/create', element: <CreateAccountPage /> },
      { path: 'wallet/new', element: <WalletStepPage step="new" /> },
      { path: 'wallet/restore', element: <WalletStepPage step="restore" /> },
      { path: 'port', element: <PortPage /> },
      { path: 'explorer', element: <ExplorerPage /> },
      { path: '*', element: <NotFoundPage /> },
    ],
  },
];

export const router = createBrowserRouter(routes, { basename: APP_BASENAME });
