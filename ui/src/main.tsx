import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import 'maplibre-gl/dist/maplibre-gl.css';
import App from './App';
import i18n from './i18n';
import { coreApi } from './services/coreApi';
import { installFocusRing } from './services/focusRing';
import { initShellAppearance } from './services/shellAppearance';
import { installWebviewGuards } from './services/webviewGuards';
import './styles.css';

/**
 * Keeps the page language in step with the interface language. It selects the
 * right fonts and glyph shapes for Chinese, Japanese and Korean, which share
 * code points.
 */
function followLanguage(): void {
  const apply = (code: string) => {
    document.documentElement.lang = code;
  };
  apply(i18n.language);
  i18n.on('languageChanged', apply);
}

/**
 * Sets up the page language, focus ring, native look (platform classes) and
 * browser-behaviour guards, then renders the app. The window stays hidden until
 * the page has loaded, so this happens before the player sees it.
 */
async function start(): Promise<void> {
  followLanguage();
  installFocusRing(document.documentElement);
  if (coreApi.isAvailable()) {
    const shell = await initShellAppearance();
    installWebviewGuards({ platform: shell.platform, isDev: import.meta.env.DEV });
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
