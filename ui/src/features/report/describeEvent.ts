import type { TFunction } from 'i18next';
import type { TurnEvent } from '../../bindings/TurnEvent';
import { formatMoney } from '../../utils/format';
import { describeWorldEvent } from '../economy/describeWorldEvent';
import type { CommandLabels } from '../game/describeCommand';

/**
 * Describes a turn event in one translated line.
 *
 * @param event - The event from the monthly report.
 * @param t - Translation function.
 * @param labels - Name lookups for routes.
 * @param locale - Locale for money.
 */
export function describeEvent(
  event: TurnEvent,
  t: TFunction,
  labels: CommandLabels,
  locale: string,
): string {
  switch (event.kind) {
    case 'aircraft_delivered':
    case 'rotation_reset':
      return t(`report:events.${event.kind}`, { aircraft: event.aircraft });
    case 'purchase_balance_paid':
      return t('report:events.purchase_balance_paid', {
        aircraft: event.aircraft,
        amount: formatMoney(event.cents, locale),
      });
    case 'modification_done':
      return t('report:events.modification_done', { aircraft: event.aircraft });
    case 'aircraft_reactivated':
      return t('report:events.aircraft_reactivated', { aircraft: event.aircraft });
    case 'seasonal_schedules_applied':
      return t('report:events.seasonal_schedules_applied', {
        season: t(`slots:season.${event.season}`),
        count: event.routes,
      });
    case 'lease_extended':
      return t('report:events.lease_extended', { aircraft: event.aircraft });
    case 'trips_not_scheduled':
      return t('report:events.trips_not_scheduled', {
        route: labels.route(event.route),
        count: event.round_trips,
      });
    case 'check_announced':
      return t('report:events.check_announced', {
        aircraft: event.aircraft,
        check: t(`common:check.${event.check}`),
        date: t('common:shortDate', event.starts),
      });
    case 'check_started':
      return t('report:events.check_started', {
        aircraft: event.aircraft,
        check: t(`common:check.${event.check}`),
        date: t('common:shortDate', event.until),
        amount: formatMoney(event.cents, locale),
      });
    case 'check_done':
      return t('report:events.check_done', {
        aircraft: event.aircraft,
        check: t(`common:check.${event.check}`),
      });
    case 'negative_cash':
      return t('report:events.negative_cash', { count: event.months });
    case 'bankrupt':
      return labels.isPlayer(event.airline)
        ? t('report:events.bankrupt')
        : t('report:events.rival_bankrupt', { airline: labels.airline(event.airline) });
    case 'airline_listed':
      return t('report:events.airline_listed', {
        airline: labels.airline(event.airline),
        amount: formatMoney(event.price_cents, locale),
        date: t('common:shortDate', event.until),
      });
    case 'airline_sold':
      return labels.isPlayer(event.buyer)
        ? t('report:events.airline_bought', { airline: labels.airline(event.airline) })
        : t('report:events.airline_sold', {
            airline: labels.airline(event.airline),
            buyer: labels.airline(event.buyer),
          });
    case 'airline_dissolved':
      return t('report:events.airline_dissolved', { airline: labels.airline(event.airline) });
    case 'slots_lost':
      return t('report:events.slots_lost', {
        airport: labels.airport(event.airport),
        count: event.weekly_movements,
      });
    case 'event_started':
      return describeWorldEvent(event.event, t, labels.airport, locale);
    case 'property_opened':
      return t('report:events.property_opened', {
        property: t(`property:kind.${event.property}`),
        airport: labels.airport(event.airport),
      });
    case 'naming_rights_ended':
      return t('report:events.naming_rights_ended', { city: labels.city(event.city) });
    case 'slots_allocated':
      return t('report:events.slots_allocated', {
        airport: labels.airport(event.airport),
        count: event.granted,
        requested: event.requested,
      });
  }
}
