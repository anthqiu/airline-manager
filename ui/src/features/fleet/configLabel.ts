import type { TFunction } from 'i18next';
import type { ConfigView } from '../../bindings/ConfigView';
import type { Retrofits } from '../../bindings/Retrofits';

/** One-letter codes of the cabin classes, in the core's order (first, business, premium economy, economy). */
export const CABIN_CODES = ['F', 'J', 'W', 'Y'] as const;

/**
 * Formats seats per class as compact codes, skipping empty classes.
 *
 * @param seats - Seats per class in the core's order.
 * @returns For example "J16 W12 Y132".
 */
export function formatSeats(seats: readonly number[]): string {
  return seats
    .map((count, i) => (count > 0 ? `${CABIN_CODES[i]}${count}` : ''))
    .filter(Boolean)
    .join(' ');
}

/**
 * Short translated names of the retrofits an aircraft has.
 *
 * @param retrofits - The retrofits.
 * @param t - Translation function of the `fleet` namespace.
 */
export function retrofitNames(retrofits: Retrofits, t: TFunction): string[] {
  const names: string[] = [];
  if (retrofits.efficientEngines) {
    names.push(t('fleet:retrofit.efficientEngines.short'));
  }
  if (retrofits.longRangeTank) {
    names.push(t('fleet:retrofit.longRangeTank.short'));
  }
  if (retrofits.wifi) {
    names.push(t('fleet:retrofit.wifi.short'));
  }
  return names;
}

/**
 * Names a configuration: type code, seats per class, economy legroom and retrofits.
 *
 * @param view - The configuration as the core describes it.
 * @param t - Translation function of the `fleet` namespace.
 * @returns For example "A20N · J16 W12 Y132 · Wi-Fi".
 */
export function configLabel(view: ConfigView, t: TFunction): string {
  const parts = [view.aircraftTypeCode, formatSeats(view.seats)];
  if (view.config.cabin.legroom !== 'standard') {
    parts.push(t(`fleet:legroom.${view.config.cabin.legroom}`));
  }
  parts.push(...retrofitNames(view.config.retrofits, t));
  return parts.join(' · ');
}

/**
 * A stable key of a configuration, for React lists and select values.
 *
 * @param view - The configuration.
 */
export function configKey(view: ConfigView): string {
  return JSON.stringify(view.config);
}
