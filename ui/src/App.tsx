import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { GameShell } from './features/game/GameShell';
import { StartScreen } from './features/start/StartScreen';
import { coreApi } from './services/coreApi';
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

/** Root component: the start screen, or the game shell once a game is running. */
export default function App() {
  const { t } = useTranslation();
  const [queryClient] = useState(createQueryClient);
  const isInGame = useUiStore((s) => s.isInGame);
  if (!coreApi.isAvailable()) {
    return <div className="status">{t('notInTauri')}</div>;
  }
  return (
    <QueryClientProvider client={queryClient}>
      {isInGame ? <GameShell /> : <StartScreen />}
    </QueryClientProvider>
  );
}
