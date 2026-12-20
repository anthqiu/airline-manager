import type { TFunction } from 'i18next';
import type { AircraftTypeId } from '../../bindings/AircraftTypeId';
import type { AirportId } from '../../bindings/AirportId';
import type { Command } from '../../bindings/Command';
import type { RouteId } from '../../bindings/RouteId';
import { formatMoney, formatPercentBp } from '../../utils/format';

/** Name lookups used to describe a command. */
export type CommandLabels = {
  /** IATA code of an airport. */
  airport: (id: AirportId) => string;
  /** "AAA–BBB" label of a route. */
  route: (id: RouteId) => string;
  /** Type code of an aircraft type. */
  aircraftType: (id: AircraftTypeId) => string;
};

/**
 * Describes a queued command in one translated line, for the pending list.
 *
 * @param command - The command as queued in the core.
 * @param t - Translation function of the `game` namespace.
 * @param labels - Name lookups.
 * @param locale - Locale for money and percentages.
 */
export function describeCommand(
  command: Command,
  t: TFunction,
  labels: CommandLabels,
  locale: string,
): string {
  const money = (cents: number) => formatMoney(cents, locale);
  switch (command.type) {
    case 'open_route':
      return t('game:commands.open_route', {
        origin: labels.airport(command.origin),
        destination: labels.airport(command.destination),
        type: labels.aircraftType(command.aircraft_type),
        trips: command.weekly_round_trips,
      });
    case 'close_route':
      return t('game:commands.close_route', { route: labels.route(command.route) });
    case 'set_frequency':
      return t('game:commands.set_frequency', {
        route: labels.route(command.route),
        trips: command.weekly_round_trips,
      });
    case 'set_route_aircraft_type':
      return t('game:commands.set_route_aircraft_type', {
        route: labels.route(command.route),
        type: labels.aircraftType(command.aircraft_type),
      });
    case 'set_base_fare':
      return t('game:commands.set_base_fare', {
        route: labels.route(command.route),
        fare: money(command.base_fare_cents),
      });
    case 'set_protection':
      return t('game:commands.set_protection', {
        route: labels.route(command.route),
        rate: formatPercentBp(command.protection_bp, locale, 0),
      });
    case 'set_overbooking':
      return t('game:commands.set_overbooking', {
        route: labels.route(command.route),
        rate: formatPercentBp(command.overbooking_bp, locale, 0),
      });
    case 'lease_aircraft':
      return t(
        command.age_years > 0
          ? 'game:commands.lease_aircraft_used'
          : 'game:commands.lease_aircraft',
        {
          type: labels.aircraftType(command.aircraft_type),
          turns: command.term_turns,
          age: command.age_years,
        },
      );
    case 'return_aircraft':
      return t('game:commands.return_aircraft', { aircraft: command.aircraft });
    case 'buy_aircraft':
      return t(
        command.age_years > 0 ? 'game:commands.buy_aircraft_used' : 'game:commands.buy_aircraft',
        { type: labels.aircraftType(command.aircraft_type), age: command.age_years },
      );
    case 'sell_aircraft':
      return t('game:commands.sell_aircraft', { aircraft: command.aircraft });
    case 'set_service_default':
      return t('game:commands.set_service_default', {
        class: t(`common:routeClass.${command.route_class}`),
        preset: t(`common:servicePreset.${command.preset}`),
      });
    case 'set_route_service':
      return t('game:commands.set_route_service', {
        route: labels.route(command.route),
        preset: t(`common:servicePreset.${command.preset}`),
      });
    case 'set_rotation':
      return t('game:commands.set_rotation', { aircraft: command.aircraft });
    case 'set_auto_rotation':
      return t('game:commands.set_auto_rotation', { aircraft: command.aircraft });
    case 'borrow':
      return t('game:commands.borrow', { amount: money(command.amount_cents) });
    case 'repay':
      return t('game:commands.repay', { amount: money(command.amount_cents) });
  }
}
