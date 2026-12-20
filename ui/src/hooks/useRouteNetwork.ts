import { useEffect, useState } from 'react';
import type { RouteNetwork } from '../bindings/RouteNetwork';
import { coreApi } from '../services/coreApi';
import { describeError } from '../services/describeError';

/** Loading state returned by {@link useRouteNetwork}. */
export type RouteNetworkState =
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ready'; network: RouteNetwork; loadMs: number };

/**
 * Loads the player's route network from the core once on mount.
 *
 * @returns The loading state, with the time the query took once ready.
 */
export function useRouteNetwork(): RouteNetworkState {
  const [state, setState] = useState<RouteNetworkState>({ status: 'loading' });

  useEffect(() => {
    let isCancelled = false;
    const started = performance.now();
    coreApi
      .getRouteNetwork()
      .then((network) => {
        if (!isCancelled) {
          setState({ status: 'ready', network, loadMs: performance.now() - started });
        }
      })
      .catch((error: unknown) => {
        if (!isCancelled) {
          setState({ status: 'error', message: describeError(error) });
        }
      });
    return () => {
      isCancelled = true;
    };
  }, []);

  return state;
}
