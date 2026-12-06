import { Suspense } from 'react';
import { NavLink, Outlet } from 'react-router';
import { BookOpen, Blocks, CandlestickChart, Link2, Wallet, type LucideIcon } from 'lucide-react';

import { DOCS_URL, REPO_URL } from '../../../site.config';
import { AccountSlot } from './AccountSlot';
import { GitHubMark, NiscoaSymbol } from './icons';
import { StatusBar } from './StatusBar';
import './shell.css';

interface NavItem {
  to: string;
  label: string;
  icon: LucideIcon;
}

/** Primary navigation, in order. Paths are relative to /app. */
const NAV: readonly NavItem[] = [
  { to: '/trade', label: 'Trade', icon: CandlestickChart },
  { to: '/wallet', label: 'Wallet', icon: Wallet },
  { to: '/port', label: 'Port', icon: Link2 },
  { to: '/explorer', label: 'Explorer', icon: Blocks },
];

/**
 * The frame every app page sits in: a slim top bar, the page, and a 24px status bar.
 * Pages render into the `<Outlet />` and are loaded lazily (see routes.tsx).
 */
export function AppShell() {
  return (
    <div className="shell">
      <a className="shell-skip" href="#content">
        Skip to content
      </a>

      <header className="shell-bar">
        {/* A plain anchor: "/" is the landing page, outside the app router. */}
        <a className="shell-brand" href="/" aria-label="Niscoa home">
          <NiscoaSymbol size={18} />
          <span className="wordmark shell-brand__wordmark">Niscoa</span>
        </a>

        <nav className="shell-nav" aria-label="Primary">
          {NAV.map(({ to, label, icon: Icon }) => (
            <NavLink key={to} to={to} className="shell-nav__link">
              <Icon size={16} strokeWidth={1.5} aria-hidden="true" />
              <span className="shell-nav__label">{label}</span>
            </NavLink>
          ))}
        </nav>

        <div className="shell-bar__end">
          {/* A plain anchor: the docs pages are outside the app router. */}
          <a className="shell-icon-link" href={DOCS_URL} aria-label="Docs" title="Docs">
            <BookOpen size={16} strokeWidth={1.5} aria-hidden="true" />
          </a>
          <a
            className="shell-icon-link"
            href={REPO_URL}
            target="_blank"
            rel="noreferrer"
            aria-label="Niscoa on GitHub (opens in a new tab)"
            title="Source on GitHub"
          >
            <GitHubMark size={16} />
          </a>
          <AccountSlot />
        </div>
      </header>

      <main id="content" className="shell-content" tabIndex={-1}>
        <Suspense fallback={<div className="shell-loading" aria-busy="true" aria-label="Loading page" />}>
          <Outlet />
        </Suspense>
      </main>

      <StatusBar />
    </div>
  );
}
