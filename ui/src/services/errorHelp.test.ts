import { describe, expect, it } from 'vitest';
import { errorHelpTopic } from './errorHelp';
import { asCommandError } from './errorMessage';

describe('errorHelpTopic', () => {
  it('sends flights that do not fit the fleet to the schedule advice', () => {
    const error = asCommandError({
      kind: 'not_enough_aircraft',
      detail: { route: 1, round_trips: 3 },
    });
    expect(errorHelpTopic(error)).toBe('fix_schedule');
  });

  it('knows save errors and leaves self-explanatory ones alone', () => {
    expect(errorHelpTopic({ kind: 'save', detail: 'disk full' })).toBe('fix_saves');
    expect(errorHelpTopic(asCommandError({ kind: 'nothing_to_modify' }))).toBeNull();
  });

  it('ignores anything that is not a core error', () => {
    for (const error of [new Error('boom'), 'boom', null, undefined, { kind: 'other' }]) {
      expect(errorHelpTopic(error)).toBeNull();
    }
  });
});
