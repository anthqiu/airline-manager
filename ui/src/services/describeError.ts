/**
 * Turns an error thrown by a core command into readable text.
 *
 * @remarks
 * Core commands reject with an `AppError` object (`{ kind, detail }`), not a
 * string. Until each kind has a translated message, this shows the kind and
 * its detail as JSON.
 *
 * @param error - Whatever the rejected promise produced.
 * @returns A one-line description.
 */
export function describeError(error: unknown): string {
  if (typeof error === 'object' && error !== null && 'kind' in error) {
    const { kind, detail } = error as { kind: unknown; detail?: unknown };
    return detail === undefined ? String(kind) : `${String(kind)}: ${JSON.stringify(detail)}`;
  }
  return String(error);
}
