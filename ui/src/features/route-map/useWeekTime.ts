import { useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import { wrapWeek } from '../../stores/flightClockStore';
import { formatClock } from '../../utils/format';

/** Minutes in a day. */
const DAY_MINUTES = 24 * 60;

/**
 * Formats minutes of the week with their weekday.
 *
 * @returns A function that turns minutes from Monday 00:00 UTC into e.g.
 *   "Tue 07:30"; values past the week wrap.
 */
export function useWeekTime(): (minuteOfWeek: number) => string {
  const { t } = useTranslation('schedule');
  return useCallback(
    (minuteOfWeek) => {
      const days = t('days', { returnObjects: true }) as string[];
      const minute = wrapWeek(minuteOfWeek);
      return `${days[Math.floor(minute / DAY_MINUTES)]} ${formatClock(minute)}`;
    },
    [t],
  );
}
