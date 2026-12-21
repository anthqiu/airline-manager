import type { TFunction } from 'i18next';
import type { TurnEvent } from '../../bindings/TurnEvent';
import { formatMoney } from '../../utils/format';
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
    case 'lease_extended':
      return t('report:events.lease_extended', { aircraft: event.aircraft });
    case 'trips_not_scheduled':
      return t('report:events.trips_not_scheduled', {
        route: labels.route(event.route),
        count: event.round_trips,
      });
    case 'negative_cash':
      return t('report:events.negative_cash', { count: event.months });
    case 'bankrupt':
      return t('report:events.bankrupt');
  }
}
