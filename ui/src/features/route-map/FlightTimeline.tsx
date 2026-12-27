import { useEffect, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { ScheduledFlight } from '../../bindings/ScheduledFlight';
import { useLocale } from '../../hooks/useLocale';
import { FLIGHT_SPEEDS, WEEK_MINUTES, useFlightClock } from '../../stores/flightClockStore';
import { formatCount } from '../../utils/format';
import { countAirborne } from './flightPosition';
import { useWeekTime } from './useWeekTime';

/** Step of the timeline's slider. Unit: minutes. */
const SLIDER_STEP_MINUTES = 5;

/** Props of {@link FlightTimeline}. */
export type FlightTimelineProps = {
  /** The flights shown, to count those in the air. */
  flights: ScheduledFlight[];
};

/**
 * The time bar of the live flights: play or pause, the playback speed, the
 * day and time shown and a slider over the week. It also runs the clock.
 */
export function FlightTimeline({ flights }: FlightTimelineProps) {
  const { t } = useTranslation('map');
  const locale = useLocale();
  const weekTime = useWeekTime();
  const minute = useFlightClock((s) => Math.floor(s.minute));
  const isPlaying = useFlightClock((s) => s.isPlaying);
  const speed = useFlightClock((s) => s.speed);
  const { setMinute, setPlaying, setSpeed } = useFlightClock.getState();
  const airborne = useMemo(() => countAirborne(flights, minute), [flights, minute]);
  const days = t('schedule:days', { returnObjects: true }) as string[];

  useEffect(() => {
    if (!isPlaying) {
      return;
    }
    let last = performance.now();
    let frame = requestAnimationFrame(function tick(now) {
      useFlightClock.getState().advance(Math.max(0, now - last));
      last = now;
      frame = requestAnimationFrame(tick);
    });
    return () => cancelAnimationFrame(frame);
  }, [isPlaying]);

  return (
    <section className="flight-timeline" aria-label={t('flights.timeline')}>
      <div className="flight-timeline-head">
        <button
          type="button"
          className="flight-play"
          aria-label={t(isPlaying ? 'flights.pause' : 'flights.play')}
          title={t(isPlaying ? 'flights.pause' : 'flights.play')}
          onClick={() => setPlaying(!isPlaying)}
        >
          <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
            <path d={isPlaying ? 'M3 2h4v12H3zM9 2h4v12H9z' : 'M4 2l10 6-10 6z'} />
          </svg>
        </button>
        <strong className="flight-clock">{weekTime(minute)} UTC</strong>
        <span className="hint">
          {t('flights.airborne', { flights: formatCount(airborne, locale) })}
        </span>
        <div className="segmented" role="group" aria-label={t('flights.speed')}>
          {FLIGHT_SPEEDS.map((option) => (
            <button
              key={option}
              type="button"
              aria-pressed={speed === option}
              title={t('flights.speedHint', { minutes: option })}
              onClick={() => setSpeed(option)}
            >
              {option}×
            </button>
          ))}
        </div>
      </div>
      <input
        type="range"
        min={0}
        max={WEEK_MINUTES - 1}
        step={SLIDER_STEP_MINUTES}
        value={minute}
        aria-label={t('flights.time')}
        aria-valuetext={`${weekTime(minute)} UTC`}
        onChange={(event) => setMinute(Number(event.target.value))}
      />
      <div className="flight-days" aria-hidden="true">
        {days.map((day) => (
          <span key={day}>{day}</span>
        ))}
      </div>
    </section>
  );
}
