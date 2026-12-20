import type { AppAction } from './shortcuts';

/** Runs an action. */
type ActionHandler = () => void;

/** Handlers of the actions that are available right now. */
const handlers = new Map<AppAction, ActionHandler>();

/**
 * Makes actions available to keyboard shortcuts and the native menu.
 *
 * @param actions - Handler per action. A later registration of the same
 *   action replaces the earlier one until it is removed.
 * @returns A function that removes these handlers again.
 *
 * @remarks
 * The native menu is built once, outside React, so screens register what
 * its items and the shortcuts do while they are mounted.
 */
export function registerAppActions(actions: Partial<Record<AppAction, ActionHandler>>): () => void {
  const entries = Object.entries(actions) as [AppAction, ActionHandler][];
  for (const [action, handler] of entries) {
    handlers.set(action, handler);
  }
  return () => {
    for (const [action, handler] of entries) {
      if (handlers.get(action) === handler) {
        handlers.delete(action);
      }
    }
  };
}

/**
 * Runs an action if a handler is registered for it.
 *
 * @returns Whether a handler ran.
 */
export function runAppAction(action: AppAction): boolean {
  const handler = handlers.get(action);
  handler?.();
  return handler !== undefined;
}
