/**
 * Paths of the wallet screens, relative to /app. One list, so the entry screen
 * and src/app/routes.tsx cannot drift apart.
 *
 *   entry       the account entry screen ("Create account" in the top bar)
 *   newAccount  make a new account: show the 24 words and confirm them
 *   restore     restore an account from its 24-word recovery phrase
 */
export const WALLET_ROUTES = {
  entry: '/wallet/create',
  newAccount: '/wallet/new',
  restore: '/wallet/restore',
} as const;
