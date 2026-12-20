import { describe, expect, it } from 'vitest';
import { describeError } from './describeError';

describe('describeError', () => {
  it('shows the kind and detail of a core error', () => {
    expect(describeError({ kind: 'no_game' })).toBe('no_game');
    expect(describeError({ kind: 'invalid_argument', detail: 'turns' })).toBe(
      'invalid_argument: "turns"',
    );
  });

  it('falls back to the string form of anything else', () => {
    expect(describeError(new Error('boom'))).toBe('Error: boom');
    expect(describeError('plain')).toBe('plain');
  });
});
