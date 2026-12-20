import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { GameShell } from './features/game/GameShell';
import { StartScreen } from './features/start/StartScreen';
import { useAppShortcuts } from './hooks/useAppShortcuts';
import { setAppMenuInGame } from './services/appMenu';
import { coreApi } from './services/coreApi';
import { useShellStore } from './stores/shellStore';
import { useUiStore } from './stores/uiStore';

/**
 * Creates the query client: core results only change through commands, so
 * queries never refetch on focus, and core errors are final, so no retries.
 */
export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: { retry: false, refetchOnWindowFocus: false, staleTime: Infinity },
      mutations: { retry: false },
    },
  });
}

/**
 * Root component: the start screen, or the game shell once a game is running.
 *
 * @remarks
 * Also owns the app-wide keyboard shortcuts, the native menu's enabled
 * state and, under the macOS overlay title bar, a drag strip for the start
 * screen (the game shell's top bar is its own drag region).
 */
export default function App() {
  const { t } = useTranslation();
  const [queryClient] = useState(createQueryClient);
  const isInGame = useUiStore((s) => s.isInGame);
  const hasOverlayTitleBar = useShellStore((s) => s.shell.overlayTitleBar);
  useAppShortcuts();
  useEffect(() => {
    void setAppMenuInGame(isInGame);
  }, [isInGame]);
  if (!coreApi.isAvailable()) {
    return <div className="status">{t('notInTauri')}</div>;
  }
  return (
    <QueryClientProvider client={queryClient}>
      {isInGame ? <GameShell /> : <StartScreen />}
      {hasOverlayTitleBar && !isInGame && <div className="title-bar-drag" data-tauri-drag-region />}
    </QueryClientProvider>
  );
}
