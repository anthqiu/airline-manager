import { describe, expect, it } from 'vitest';
import { LANGUAGES } from '../i18n';

/** Every translation file, keyed by path, e.g. `./en/fleet.json`. */
const FILES = import.meta.glob<Record<string, unknown>>('./*/*.json', {
  eager: true,
  import: 'default',
});

/** Lists every text of a language by its full key, e.g. `fleet.cabin.title`. */
function textsOf(language: string): Map<string, string> {
  const texts = new Map<string, string>();
  const visit = (value: unknown, key: string) => {
    if (typeof value === 'string') {
      texts.set(key, value);
    } else {
      for (const [name, child] of Object.entries(value as object)) {
        visit(child, `${key}.${name}`);
      }
    }
  };
  for (const [path, content] of Object.entries(FILES)) {
    const [, folder, file] = path.split('/');
    if (folder === language) {
      visit(content, file.replace('.json', ''));
    }
  }
  return texts;
}

const PLURAL_SUFFIX = /_(zero|one|two|few|many|other)$/;

/** Key without its plural form, since languages differ in the forms they need. */
const baseKey = (key: string) => key.replace(PLURAL_SUFFIX, '');

/** Names of the placeholders in a text, sorted and without repeats. */
const placeholders = (text: string) =>
  [...new Set([...text.matchAll(/\{\{(.*?)\}\}/g)].map((match) => match[1]))].sort();

const english = textsOf('en');

describe.each(LANGUAGES.map((l) => l.code))('translations in %s', (language) => {
  const texts = textsOf(language);

  it('has the same keys as English', () => {
    const keys = (all: Map<string, string>) => [...new Set([...all.keys()].map(baseKey))].sort();
    expect(keys(texts)).toEqual(keys(english));
  });

  it('has a text for every key', () => {
    expect([...texts].filter(([, text]) => text.trim() === '')).toEqual([]);
  });

  it('uses the same placeholders as English', () => {
    const wrong = [...texts].filter(([key, text]) => {
      const source = english.get(key) ?? english.get(`${baseKey(key)}_other`) ?? '';
      // A singular form may spell the number out.
      const isSingular = key.endsWith('_one');
      const expected = placeholders(source).filter((name) => !(isSingular && name === 'count'));
      const actual = placeholders(text).filter((name) => !(isSingular && name === 'count'));
      return expected.join() !== actual.join();
    });
    expect(wrong).toEqual([]);
  });

  it('has every plural form the language needs', () => {
    // `many` in Spanish and French only applies from a million up, which no count reaches.
    const forms = new Intl.PluralRules(language)
      .resolvedOptions()
      .pluralCategories.filter((form) => form !== 'many');
    const plurals = new Set(
      [...english.keys()].filter((key) => PLURAL_SUFFIX.test(key)).map(baseKey),
    );
    const missing = [...plurals].flatMap((key) =>
      forms.map((form) => `${key}_${form}`).filter((name) => !texts.has(name)),
    );
    expect(missing).toEqual([]);
  });
});
