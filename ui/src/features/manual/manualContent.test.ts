import { beforeAll, describe, expect, it } from 'vitest';
import type { ManualFacts } from '../../bindings/ManualFacts';
import i18n, { LANGUAGES } from '../../i18n';
import { TOUR_STEPS } from '../tour/tourSteps';
import { MANUAL_CHAPTERS, MANUAL_TOPICS, TOPIC_LINKS } from './manualTopics';
import { manualValues } from './manualValues';

// The generated binding lists every figure the core sends.
const BINDING = Object.values(
  import.meta.glob<string>('../../bindings/ManualFacts.ts', {
    eager: true,
    query: '?raw',
    import: 'default',
  }),
)[0];
const FACTS = Object.fromEntries(
  [...BINDING.matchAll(/^(\w+): number/gm)].map((match) => [match[1], 1]),
) as unknown as ManualFacts;

describe.each(LANGUAGES.map((l) => l.code))('manual and tour text in %s', (language) => {
  beforeAll(async () => {
    await i18n.changeLanguage(language);
  });

  /** Text of a key in this language only, without the English fallback. */
  const textOf = (key: string): string[] => {
    const [namespace, path] = key.split(':');
    const raw: unknown = i18n.getResource(language, namespace, path);
    expect(raw, key).toBeTruthy();
    const values = manualValues(FACTS, i18n.t, language);
    return (Array.isArray(raw) ? raw : [raw]).map((_, index) =>
      Array.isArray(raw)
        ? i18n.t(`${key}.${index}`, values)
        : i18n.t(key, { ...values, number: 1, count: 1 }),
    );
  };

  it('has a title for every chapter', () => {
    for (const { id } of MANUAL_CHAPTERS) {
      textOf(`manual:chapters.${id}`);
    }
  });

  it('has a complete text for exactly the listed topics, quoting only known figures', () => {
    for (const topic of MANUAL_TOPICS) {
      for (const part of ['title', 'summary', 'body']) {
        for (const text of textOf(`manual:topics.${topic}.${part}`)) {
          expect(text, topic).toBeTruthy();
          expect(text, topic).not.toMatch(/\{\{|\}\}|undefined|NaN/);
        }
      }
    }
    const translated = i18n.getResource(language, 'manual', 'topics') as object;
    expect(Object.keys(translated).sort()).toEqual([...MANUAL_TOPICS].sort());
  });

  it('has a complete text for every step of the tour', () => {
    for (const { id } of TOUR_STEPS) {
      textOf(`tour:steps.${id}.title`);
      for (const text of textOf(`tour:steps.${id}.text`)) {
        expect(text, id).not.toMatch(/\{\{|\}\}|undefined|NaN/);
      }
    }
    textOf('tour:steps.finish.textNewAirline');
  });
});

describe('manual topics', () => {
  it('are listed once and never relate to themselves', () => {
    expect(new Set(MANUAL_TOPICS).size).toBe(MANUAL_TOPICS.length);
    for (const topic of MANUAL_TOPICS) {
      expect(TOPIC_LINKS[topic].related).not.toContain(topic);
    }
  });
});

describe('manualValues', () => {
  it('formats a figure by the unit its name ends in', () => {
    const facts = {
      slotUseBp: 8000,
      cCheckIntervalTurns: 24,
      usedLeaseDeliveryTurns: 0,
      usedDeliveryTurns: 1,
      newDeliveryTurns: 3,
      airportOpenClockMinute: 360,
      stadiumMinPopulationThousands: 1500,
      maxExtraHubs: 4,
    } as ManualFacts;
    expect(manualValues(facts, i18n.getFixedT('en'), 'en')).toEqual({
      slotUseBp: '80%',
      cCheckIntervalTurns: '24 months',
      usedLeaseDeliveryTurns: 'this month',
      usedDeliveryTurns: 'next month',
      newDeliveryTurns: 'in 3 months',
      airportOpenClockMinute: '06:00',
      stadiumMinPopulationThousands: '1,500,000',
      maxExtraHubs: '4',
    });
  });
});
