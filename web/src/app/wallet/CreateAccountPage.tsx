import { Button } from '@astryxdesign/core/Button';
import { Link } from '@astryxdesign/core/Link';

import { usePageTitle } from '../shell/usePageTitle';
import { WALLET_ROUTES } from './routes';
import './create-account.css';

/**
 * The account entry screen, the first screen after "Create account".
 *
 * Wide screens: the column of choices on the left, the owner's photo of rock
 * and surf tall on the right. Narrow screens: the photo becomes a short band
 * above the column. The shell header already shows the logo, and the status
 * bar already shows the devnet and audit status, so the column repeats neither.
 *
 * The photo files live in public/img/account/ (800, 1200 and 1600 px wide,
 * 4:5). The `sizes` value below must match the photo box in
 * create-account.css, so the browser never picks a file smaller than the box.
 *
 * The steps behind the two buttons are built on top of this screen. Until then
 * their routes render a placeholder (see WalletStepPage.tsx).
 */

const PHOTO = '/img/account/rock-surf';
const PHOTO_WIDTHS = [800, 1200, 1600] as const;

function srcset(format: 'avif' | 'webp'): string {
  return PHOTO_WIDTHS.map((width) => `${PHOTO}-${width}.${format} ${width}w`).join(', ');
}

/*
 * How wide the photo is drawn, which is not always the width of its box.
 * Wide screens (56.25rem and up): the box is 4:5 or narrower, and with
 * object-fit: cover the photo is then drawn at 0.8 times the box height. The
 * box height is the window height less the shell bars (4.5rem) and the insets,
 * so the drawn width is under 80vh - 3.5rem. Narrow: a band as wide as the
 * column. Both are capped at 50rem, which keeps the 1600 px file sharp at a
 * pixel ratio of 2. The numbers err on the large side, so the browser never
 * picks a file that is too small.
 */
const PHOTO_SIZES = '(min-width: 56.25rem) min(80vh - 3.5rem, 50rem), min(100vw - 2.5rem, 50rem)';

export default function CreateAccountPage() {
  usePageTitle('Set up your account');

  return (
    <div className="account-entry">
      <section className="account-entry__column" aria-labelledby="account-entry-title">
        <h1 id="account-entry-title" className="account-entry__title">
          Set up your account
        </h1>
        <p className="account-entry__lede">Your keys stay on this device.</p>

        <div className="account-entry__actions">
          <Button
            className="account-entry__primary"
            label="Create a new account"
            variant="primary"
            size="lg"
            width="100%"
            href={WALLET_ROUTES.newAccount}
          />
          <Button
            className="account-entry__secondary"
            label="Restore from a recovery phrase"
            variant="secondary"
            size="lg"
            width="100%"
            href={WALLET_ROUTES.restore}
          />
        </div>

        <p className="account-entry__alt">
          <Link href="/trade" color="secondary" hasUnderline>
            Practise trading with paper money
          </Link>
        </p>
      </section>

      <div className="account-entry__photo" aria-hidden="true">
        <picture>
          <source type="image/avif" srcSet={srcset('avif')} sizes={PHOTO_SIZES} />
          <source type="image/webp" srcSet={srcset('webp')} sizes={PHOTO_SIZES} />
          <img
            className="account-entry__img"
            src={`${PHOTO}-1200.webp`}
            srcSet={srcset('webp')}
            sizes={PHOTO_SIZES}
            width={1600}
            height={2000}
            alt=""
            decoding="async"
            fetchPriority="high"
          />
        </picture>
      </div>
    </div>
  );
}
