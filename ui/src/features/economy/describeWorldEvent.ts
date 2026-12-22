import type { TFunction } from 'i18next';
import type { AirportId } from '../../bindings/AirportId';
import type { WorldEvent } from '../../bindings/WorldEvent';
import { formatDecimal, formatPercentBp } from '../../utils/format';

/**
 * Name of a country in the given locale.
 *
 * @param isoCountry - ISO 3166-1 alpha-2 code.
 * @param locale - BCP 47 locale.
 * @returns The localised name, or the code when the platform has none.
 */
export function countryName(isoCountry: string, locale: string): string {
  try {
    return new Intl.DisplayNames([locale], { type: 'region' }).of(isoCountry) ?? isoCountry;
  } catch {
    return isoCountry;
  }
}

/**
 * Where a random event is, in words.
 *
 * @param event - The event.
 * @param t - Translation function.
 * @param airport - Label of an airport.
 * @param locale - Locale for country names.
 */
export function eventPlace(
  event: WorldEvent,
  t: TFunction,
  airport: (id: AirportId) => string,
  locale: string,
): string {
  const scope = event.scope;
  switch (scope.kind) {
    case 'airport':
      return airport(scope.airport);
    case 'country':
      return countryName(scope.iso_country, locale);
    case 'volcano':
      return scope.name;
    case 'region':
      return t(`economy:region.${scope.key}`);
    case 'world':
      return t('economy:events.worldwide');
  }
}

/**
 * Describes a random event in one translated line.
 *
 * @param event - The event.
 * @param t - Translation function.
 * @param airport - Label of an airport.
 * @param locale - Locale for numbers and country names.
 */
export function describeWorldEvent(
  event: WorldEvent,
  t: TFunction,
  airport: (id: AirportId) => string,
  locale: string,
): string {
  const place = eventPlace(event, t, airport, locale);
  const d = event.disruption;
  const days = d
    ? d.days > 1
      ? t('economy:events.days', { from: d.firstDay, to: d.firstDay + d.days - 1 })
      : t('economy:events.day', { day: d.firstDay })
    : '';
  const cancel = d ? formatPercentBp(d.cancelBp, locale, 0) : '';
  return t(`economy:events.kind.${event.kind}`, {
    place,
    days,
    cancel,
    radius: event.scope.kind === 'volcano' ? event.scope.radius_km : 0,
    cut: formatPercentBp(event.demandCutBp, locale, 0),
    rise: formatDecimal(event.fuelRiseBp / 10000, locale),
  });
}
