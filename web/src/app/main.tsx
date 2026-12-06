import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { RouterProvider } from 'react-router/dom';
import { LinkProvider } from '@astryxdesign/core/Link';
import { Theme } from '@astryxdesign/core/theme';

import './app.css';
import { router } from './routes';
import { RouterLink } from './shell/RouterLink';
import { niscoaTheme } from './theme';

const container = document.getElementById('root');
if (!container) throw new Error('app/index.html has no #root element');

createRoot(container).render(
  <StrictMode>
    {/* One fixed dark theme. `mode` is never read from the system or the user. */}
    <Theme theme={niscoaTheme} mode="dark">
      <LinkProvider component={RouterLink}>
        <RouterProvider router={router} />
      </LinkProvider>
    </Theme>
  </StrictMode>,
);
