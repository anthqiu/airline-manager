import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import 'maplibre-gl/dist/maplibre-gl.css';
import App from './App';
import './i18n';
import { installAppMenu } from './services/appMenu';
import { coreApi } from './services/coreApi';
import { initShellAppearance } from './services/shellAppearance';
import { installWebviewGuards } from './services/webviewGuards';
import './styles.css';

/**
 * Sets up the native look (platform classes, accent colour, macOS menu bar)
 * and browser-behaviour guards, then renders the app. The window stays
 * hidden until the page has loaded, so this happens before the player sees it.
 */
async function start(): Promise<void> {
  if (coreApi.isAvailable()) {
    const shell = await initShellAppearance();
    installWebviewGuards({ platform: shell.platform, isDev: import.meta.env.DEV });
    if (shell.platform === 'macos') {
      await installAppMenu().catch((error: unknown) => {
        console.error('could not build the menu bar', error);
      });
    }
  }
  const rootElement = document.getElementById('root');
  if (rootElement) {
    createRoot(rootElement).render(
      <StrictMode>
        <App />
      </StrictMode>,
    );
  }
}

void start();
