import type { AppError } from '../bindings/AppError';
import type { CabinError } from '../bindings/CabinError';
import type { CommandError } from '../bindings/CommandError';
import i18n from '../i18n';
import { formatMoney, formatPercentBp } from '../utils/format';
import { describeError } from './describeError';

/**
 * Turns an error thrown by a core command into a translated message.
 *
 * @remarks
 * Unwraps `session` → `command` errors down to the core's `CommandError`
 * and looks up `errors:<kind>` (or `errors:command.<kind>`; a plain-string
 * detail such as an `AmountProblem` selects `<key>_<detail>` when present, and a
 * tagged detail such as a `CabinError` selects `<key>.<kind>`). Detail fields
 * become interpolation values: names ending in `_cents` are formatted as
 * money and names ending in `_bp` as percentages. Kinds without a message
 * fall back to {@link describeError}.
 *
 * @param error - Whatever the rejected promise produced.
 * @returns A one-line message in the current language.
 */
export function errorMessage(error: unknown): string {
  if (typeof error !== 'object' || error === null || !('kind' in error)) {
    return describeError(error);
  }
  let key = `errors:${String((error as { kind: unknown }).kind)}`;
  let detail = (error as { detail?: unknown }).detail;
  if (isKinded(detail) && key === 'errors:session') {
    key = `errors:session.${detail.kind}`;
    if (detail.kind === 'command' && isKinded(detail.detail)) {
      key = `errors:command.${detail.detail.kind}`;
      detail = detail.detail.detail;
    } else {
      detail = undefined;
    }
  }
  // A detail that is itself a tagged enum (such as a cabin error) selects a
  // nested message when one exists.
  if (isKinded(detail) && i18n.exists(`${key}.${detail.kind}`)) {
    key = `${key}.${detail.kind}`;
    detail = detail.detail ?? withoutKind(detail);
  }
  if (typeof detail === 'string' && i18n.exists(`${key}_${detail}`)) {
    key = `${key}_${detail}`;
  }
  if (!i18n.exists(key)) {
    return describeError(error);
  }
  return i18n.t(key, interpolationValues(detail));
}

/** Whether a value is an adjacently tagged enum value (`{ kind, detail? }`). */
function isKinded(value: unknown): value is { kind: string; detail?: unknown } {
  return typeof value === 'object' && value !== null && 'kind' in value;
}

/** A tagged value without its tag, for interpolation. */
function withoutKind(value: { kind: string }): Record<string, unknown> {
  return Object.fromEntries(Object.entries(value).filter(([name]) => name !== 'kind'));
}

/** Flattens an error detail into interpolation values. */
function interpolationValues(detail: unknown): Record<string, string | number> {
  const locale = i18n.language;
  if (detail === undefined || detail === null) {
    return {};
  }
  if (typeof detail !== 'object') {
    return { value: String(detail) };
  }
  const values: Record<string, string | number> = {};
  for (const [name, value] of Object.entries(detail)) {
    if (typeof value === 'number' && name.endsWith('_cents')) {
      values[name] = formatMoney(value, locale);
    } else if (typeof value === 'number' && name.endsWith('_bp')) {
      values[name] = formatPercentBp(value, locale, 0);
    } else if (typeof value === 'number' || typeof value === 'string') {
      values[name] = value;
    } else {
      values[name] = JSON.stringify(value);
    }
  }
  if (isKinded(detail)) {
    values.kind = detail.kind;
  }
  return values;
}

/**
 * Translates a core `CommandError` reported as data (e.g. a market's problem).
 *
 * @param error - The command error.
 * @returns A one-line message in the current language.
 */
export function commandErrorMessage(error: CommandError): string {
  return errorMessage(asCommandError(error));
}

/**
 * Wraps a core `CommandError` reported as data the way a rejected command
 * arrives, for components that show any error.
 *
 * @param error - The command error.
 * @returns The same error as an `AppError`.
 */
export function asCommandError(error: CommandError): AppError {
  return { kind: 'session', detail: { kind: 'command', detail: error } };
}

/**
 * Translates a cabin layout problem reported by a cabin preview.
 *
 * @param error - The cabin error.
 * @returns A one-line message in the current language.
 */
export function cabinErrorMessage(error: CabinError): string {
  return commandErrorMessage({ kind: 'invalid_cabin', detail: error });
}
