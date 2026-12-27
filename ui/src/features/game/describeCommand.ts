import type { TFunction } from 'i18next';
import type { AircraftTypeId } from '../../bindings/AircraftTypeId';
import type { AirlineId } from '../../bindings/AirlineId';
import type { AirportId } from '../../bindings/AirportId';
import type { CityId } from '../../bindings/CityId';
import type { Command } from '../../bindings/Command';
import type { RouteAssignment } from '../../bindings/RouteAssignment';
import type { RouteId } from '../../bindings/RouteId';
import type { ServicePresetId } from '../../bindings/ServicePresetId';
import { formatMoney, formatPercentBp } from '../../utils/format';
import { CABIN_CODES } from '../fleet/configLabel';

/** Name lookups used to describe a command. */
export type CommandLabels = {
  /** IATA code of an airport. */
  airport: (id: AirportId) => string;
  /** "AAA–BBB" label of a route. */
  route: (id: RouteId) => string;
  /** Type code of an aircraft type. */
  aircraftType: (id: AircraftTypeId) => string;
  /** Name of an airline. */
  airline: (id: AirlineId) => string;
  /** Whether an airline is the player's. */
  isPlayer: (id: AirlineId) => boolean;
  /** Name of one of the player's service presets. */
  servicePreset: (id: ServicePresetId) => string;
  /** Name of a city. */
  city: (id: CityId) => string;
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
        route: command.stops.map(labels.airport).join('–'),
        types: describeAssignments(command.assignments, labels),
        trips: command.assignments.reduce((sum, a) => sum + a.weeklyRoundTrips, 0),
      });
    case 'close_route':
      return t('game:commands.close_route', { route: labels.route(command.route) });
    case 'set_route_fleet':
      return t('game:commands.set_route_fleet', {
        route: labels.route(command.route),
        types: describeAssignments(command.assignments, labels),
      });
    case 'set_fare_levels':
      return t('game:commands.set_fare_levels', {
        route: labels.route(command.route),
        levels: command.fare_levels_bp.every((bp) => bp === command.fare_levels_bp[0])
          ? formatPercentBp(command.fare_levels_bp[0], locale, 0)
          : command.fare_levels_bp
              .map((bp, c) => `${CABIN_CODES[c]} ${formatPercentBp(bp, locale, 0)}`)
              .join(' · '),
      });
    case 'set_fare_factor':
      return command.fare_factor_bp === null
        ? t('game:commands.clear_fare_factor', {
            route: labels.route(command.route),
            type: labels.aircraftType(command.config.aircraftType),
          })
        : t('game:commands.set_fare_factor', {
            route: labels.route(command.route),
            type: labels.aircraftType(command.config.aircraftType),
            factor: formatPercentBp(command.fare_factor_bp, locale, 0),
          });
    case 'set_random_events':
      return t('game:commands.set_random_events', {
        frequency: t(`economy:events.frequencyOption.${command.frequency}`),
      });
    case 'set_protection':
      return t('game:commands.set_protection', {
        route: labels.route(command.route),
        rate: formatPercentBp(10000 - command.protection_bp, locale, 0),
      });
    case 'set_discount_mode':
      return t(`game:commands.set_discount_mode.${command.mode.kind}`, {
        route: labels.route(command.route),
        low:
          command.mode.kind === 'seasonal' ? formatPercentBp(command.mode.low_bp, locale, 0) : '',
        mid:
          command.mode.kind === 'seasonal' ? formatPercentBp(command.mode.mid_bp, locale, 0) : '',
        peak:
          command.mode.kind === 'seasonal' ? formatPercentBp(command.mode.peak_bp, locale, 0) : '',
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
    case 'lease_used_aircraft':
      return t('game:commands.lease_aircraft_used', {
        type: labels.aircraftType(command.listing.aircraftType),
        turns: command.term_turns,
        age: command.listing.ageYears,
      });
    case 'buy_used_aircraft':
      return t('game:commands.buy_aircraft_used', {
        type: labels.aircraftType(command.listing.aircraftType),
        age: command.listing.ageYears,
      });
    case 'modify_aircraft':
      return t('game:commands.modify_aircraft', { aircraft: command.aircraft });
    case 'modify_configuration':
      return t('game:commands.modify_configuration', {
        type: labels.aircraftType(command.config.aircraftType),
      });
    case 'sell_aircraft':
      return t('game:commands.sell_aircraft', { aircraft: command.aircraft });
    case 'store_aircraft':
      return t('game:commands.store_aircraft', { aircraft: command.aircraft });
    case 'reactivate_aircraft':
      return t('game:commands.reactivate_aircraft', { aircraft: command.aircraft });
    case 'set_service_default':
      return t('game:commands.set_service_default', {
        class: t(`common:routeClass.${command.route_class}`),
        preset: labels.servicePreset(command.preset),
      });
    case 'set_route_service':
      return t('game:commands.set_route_service', {
        route: labels.route(command.route),
        preset: labels.servicePreset(command.preset),
      });
    case 'save_service_preset':
      return command.preset === null
        ? t('game:commands.new_service_preset', { name: command.name.trim() })
        : t('game:commands.edit_service_preset', { preset: labels.servicePreset(command.preset) });
    case 'hire_vp':
      return t('game:commands.hire_vp', {
        role: t(`vps:roles.${command.role}.name`),
        skill: command.skill,
        plan: t(`vps:plans.${command.plan}`),
      });
    case 'fire_vp':
      return t('game:commands.fire_vp', { role: t(`vps:roles.${command.role}.name`) });
    case 'delete_service_preset':
      return t(
        command.preset < 3
          ? 'game:commands.reset_service_preset'
          : 'game:commands.delete_service_preset',
        { preset: labels.servicePreset(command.preset) },
      );
    case 'set_rotation':
      return t('game:commands.set_rotation', { aircraft: command.aircraft });
    case 'set_auto_rotation':
      return t('game:commands.set_auto_rotation', { aircraft: command.aircraft });
    case 'start_check':
      return t('game:commands.start_check', {
        aircraft: command.aircraft,
        check: t(`common:check.${command.check}`),
      });
    case 'set_turnaround_buffer':
      return t('game:commands.set_turnaround_buffer', { minutes: command.minutes });
    case 'request_slots':
      return command.weekly_movements === 0
        ? t('game:commands.cancel_slot_request', { airport: labels.airport(command.airport) })
        : t('game:commands.request_slots', {
            airport: labels.airport(command.airport),
            count: command.weekly_movements,
          });
    case 'set_hub':
      return t(command.is_hub ? 'game:commands.add_hub' : 'game:commands.remove_hub', {
        airport: labels.airport(command.airport),
      });
    case 'set_hub_schedule':
      return t('game:commands.set_hub_schedule', {
        airport: labels.airport(command.airport),
        schedule: t(`hubs:schedules.${command.schedule}`),
      });
    case 'return_slots':
      return t('game:commands.return_slots', {
        airport: labels.airport(command.airport),
        count: command.weekly_movements,
      });
    case 'buy_airline':
      return t('game:commands.buy_airline', { airline: labels.airline(command.target) });
    case 'borrow':
      return t('game:commands.borrow', { amount: money(command.amount_cents) });
    case 'build_property':
    case 'sell_property':
      return t(`game:commands.${command.type}`, {
        property: t(`property:kind.${command.property}`),
        airport: labels.airport(command.airport),
      });
    case 'buy_naming_rights':
    case 'end_naming_rights':
      return t(`game:commands.${command.type}`, { city: labels.city(command.city) });
    case 'repay':
      return t('game:commands.repay', { amount: money(command.amount_cents) });
  }
}

/**
 * "A20N 7×, CONC 7× 200%": the types, weekly round trips (summer/winter for
 * a seasonal schedule) and any fare factor of route assignments.
 */
function describeAssignments(assignments: RouteAssignment[], labels: CommandLabels): string {
  return assignments
    .map(
      (a) =>
        `${labels.aircraftType(a.config.aircraftType)} ${a.seasonal ? `${a.seasonal.summer}/${a.seasonal.winter}` : a.weeklyRoundTrips}×${a.fareFactorBp !== undefined ? ` ${a.fareFactorBp / 100}%` : ''}`,
    )
    .join(', ');
}
