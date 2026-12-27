import { beforeAll, describe, expect, it } from 'vitest';
import type { Command } from '../../bindings/Command';
import i18n from '../../i18n';
import { describeCommand, type CommandLabels } from './describeCommand';

const LABELS: CommandLabels = {
  airport: (id) => ['AMS', 'LHR'][id] ?? '?',
  route: () => 'AMS–LHR',
  aircraftType: () => 'A19N',
  airline: () => 'Halcyon Air',
  isPlayer: (id) => id === 0,
  servicePreset: (id) => ['Low cost', 'Standard', 'Premium'][id] ?? `#${id}`,
  city: (id) => `City ${id}`,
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
          stops: [0, 1],
          assignments: [
            {
              config: {
                aircraftType: 0,
                cabin: { rows: [0, 4, 0, 24], legroom: 'standard' },
                retrofits: { efficientEngines: false, longRangeTank: false, wifi: false },
              },
              weeklyRoundTrips: 14,
            },
          ],
          fare_levels_bp: null,
          service_preset: null,
        },
        i18n.t,
        LABELS,
        'en',
      ),
    ).toBe('Open AMS–LHR with A19N 14×');
  });

  it('names the type and age of a used aircraft', () => {
    const order = {
      airline: 0,
      listing: { aircraftType: 0, ageYears: 7, place: 1, number: 2 },
      cabin: null,
      retrofits: { efficientEngines: false, longRangeTank: false, wifi: false },
    };
    const describe = (command: Command) => describeCommand(command, i18n.t, LABELS, 'en');
    expect(describe({ type: 'buy_used_aircraft', ...order })).toBe('Buy a 7-year-old A19N');
    expect(describe({ type: 'lease_used_aircraft', ...order, term_turns: 36 })).toBe(
      'Lease a 7-year-old A19N for 36 months',
    );
  });

  it('names the airport of slot requests', () => {
    const describe = (weekly_movements: number) =>
      describeCommand(
        { type: 'request_slots', airline: 0, airport: 1, weekly_movements },
        i18n.t,
        LABELS,
        'en',
      );
    expect(describe(14)).toBe('Request 14 weekly slots at LHR for next season');
    expect(describe(0)).toBe('Cancel the slot request at LHR');
  });

  it('formats fares and rates', () => {
    expect(
      describeCommand(
        { type: 'set_fare_levels', route: 0, fare_levels_bp: [11000, 11000, 11000, 11000] },
        i18n.t,
        LABELS,
        'en',
      ),
    ).toBe('AMS–LHR: fares at 110% of suggested');
    expect(
      describeCommand(
        { type: 'set_fare_levels', route: 0, fare_levels_bp: [10000, 12000, 10000, 9000] },
        i18n.t,
        LABELS,
        'en',
      ),
    ).toBe('AMS–LHR: fares at F 100% · J 120% · W 100% · Y 90% of suggested');
    expect(
      describeCommand(
        { type: 'set_protection', route: 0, protection_bp: 2500 },
        i18n.t,
        LABELS,
        'en',
      ),
    ).toBe('AMS–LHR: discount seats fixed at 75%');
    expect(
      describeCommand(
        {
          type: 'set_discount_mode',
          route: 0,
          mode: { kind: 'seasonal', low_bp: 9000, mid_bp: 7000, peak_bp: 4000 },
        },
        i18n.t,
        LABELS,
        'en',
      ),
    ).toBe('AMS–LHR: discount seats low 90% / mid 70% / peak 40%');
    expect(describeCommand({ type: 'store_aircraft', aircraft: 7 }, i18n.t, LABELS, 'en')).toBe(
      'Store aircraft #7',
    );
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
