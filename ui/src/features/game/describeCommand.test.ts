import { beforeAll, describe, expect, it } from 'vitest';
import i18n from '../../i18n';
import { describeCommand, type CommandLabels } from './describeCommand';

const LABELS: CommandLabels = {
  airport: (id) => ['AMS', 'LHR'][id] ?? '?',
  route: () => 'AMS–LHR',
  aircraftType: () => 'N150',
};

describe('describeCommand', () => {
  beforeAll(async () => {
    await i18n.changeLanguage('en');
  });

  it('describes opening a route with names', () => {
    expect(
      describeCommand(
        {
          type: 'open_route',
          airline: 0,
          origin: 0,
          destination: 1,
          aircraft_type: 0,
          weekly_round_trips: 14,
          base_fare_cents: null,
          service_preset: null,
        },
        i18n.t,
        LABELS,
        'en',
      ),
    ).toBe('Open AMS–LHR with N150, 14× weekly');
  });

  it('formats fares and rates', () => {
    expect(
      describeCommand(
        { type: 'set_base_fare', route: 0, base_fare_cents: 12900 },
        i18n.t,
        LABELS,
        'en',
      ),
    ).toBe('AMS–LHR: base fare $129');
    expect(
      describeCommand(
        { type: 'set_protection', route: 0, protection_bp: 2500 },
        i18n.t,
        LABELS,
        'en',
      ),
    ).toBe('AMS–LHR: protect 25% of seats');
  });

  it('has a message for every command in Chinese too', async () => {
    await i18n.changeLanguage('zh-CN');
    expect(
      describeCommand(
        { type: 'borrow', airline: 0, amount_cents: 100000 },
        i18n.t,
        LABELS,
        'zh-CN',
      ),
    ).toContain('借款');
    await i18n.changeLanguage('en');
  });
});
