import { beforeAll, describe, expect, it } from 'vitest';
import i18n from '../i18n';
import { commandErrorMessage, errorMessage } from './errorMessage';

describe('errorMessage', () => {
  beforeAll(async () => {
    await i18n.changeLanguage('en');
  });

  it('translates top-level app errors', () => {
    expect(errorMessage({ kind: 'no_game' })).toBe('No game is running.');
  });

  it('unwraps command errors and formats money details', () => {
    expect(
      errorMessage({
        kind: 'session',
        detail: {
          kind: 'command',
          detail: { kind: 'not_enough_cash', detail: { needed_cents: 150000, cash_cents: 2500 } },
        },
      }),
    ).toBe('Not enough cash: $1,500 needed, $25 available.');
  });

  it('selects the message of a plain-string detail', () => {
    expect(commandErrorMessage({ kind: 'invalid_amount', detail: 'not_positive' })).toBe(
      'Enter an amount above zero.',
    );
  });

  it('translates session errors without detail', () => {
    expect(errorMessage({ kind: 'session', detail: { kind: 'game_over' } })).toBe(
      'The airline is bankrupt; the game is over.',
    );
  });

  it('falls back to the raw form for unknown kinds', () => {
    expect(errorMessage({ kind: 'something_new', detail: 3 })).toBe('something_new: 3');
    expect(errorMessage('plain')).toBe('plain');
  });
});
