import { useTranslation } from 'react-i18next';
import type { AircraftTimeline } from '../../bindings/AircraftTimeline';
import type { TimelineLeg } from '../../bindings/TimelineLeg';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { SERIES_COLORS } from '../../components/chartOptions';
import { useOverview, useReport, useSchedule, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { useCommandLabels } from '../game/useCommandLabels';
import { formatClock, formatDuration, formatPercentBp } from '../../utils/format';

/** Minutes in the weekly schedule. */
const WEEK_MINUTES = 7 * 24 * 60;
/** Minutes in a day. */
const DAY_MINUTES = 24 * 60;
/** Step between the turnaround buffer choices. Unit: minutes. */
const BUFFER_STEP_MINUTES = 5;

/**
 * The weekly schedule as a Gantt chart: one row per aircraft, one bar per
 * leg, Monday 00:00 to Sunday 24:00 (UTC). Trips the planner could not fit
 * are listed above the chart.
 */
export function ScheduleScreen() {
  const { t } = useTranslation('schedule');
  const schedule = useSchedule();
  const labels = useCommandLabels();

  if (schedule.isError) {
    return <div className="status">{errorMessage(schedule.error)}</div>;
  }
  if (!schedule.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  const days = t('days', { returnObjects: true }) as string[];
  return (
    <section className="page">
      <header className="screen-header">
        <h1>
          {t('title')} <HelpButton topic="schedule" />
        </h1>
      </header>
      <BufferControl />
      {schedule.data.unscheduled.length > 0 && (
        <div className="callout tone-warning">
          <strong>{t('unscheduledTitle')}</strong> <HelpButton topic="fix_schedule" />
          <ul>
            {schedule.data.unscheduled.map((u) => (
              <li key={u.route}>
                {t('unscheduled', { route: labels.route(u.route), count: u.roundTrips })}
              </li>
            ))}
          </ul>
          <p className="hint">{t('unscheduledHint')}</p>
        </div>
      )}
      {schedule.data.aircraft.length === 0 ? (
        <p className="empty">{t('empty')}</p>
      ) : (
        <div className="gantt" role="table" aria-label={t('title')}>
          <div className="gantt-row gantt-head" role="row">
            <div className="gantt-label" role="columnheader" />
            <div className="gantt-track" role="columnheader">
              {days.map((day, index) => (
                <span key={day} className="gantt-day" style={{ left: `${(index / 7) * 100}%` }}>
                  {day}
                </span>
              ))}
            </div>
          </div>
          {schedule.data.aircraft.map((timeline) => (
            <TimelineRow key={timeline.aircraft} timeline={timeline} />
          ))}
        </div>
      )}
      <p className="hint">{t('hint')}</p>
    </section>
  );
}

/**
 * The airline's turnaround buffer, which trades aircraft use for punctuality,
 * with last month's on-time rate next to it.
 */
function BufferControl() {
  const { t } = useTranslation('schedule');
  const locale = useLocale();
  const overview = useOverview();
  const report = useReport();
  const submit = useSubmitCommand();
  if (!overview.data) {
    return null;
  }
  const { airline, turnaroundBufferMinutes, maxTurnaroundBufferMinutes } = overview.data;
  const choices = Array.from(
    { length: Math.floor(maxTurnaroundBufferMinutes / BUFFER_STEP_MINUTES) + 1 },
    (_, index) => index * BUFFER_STEP_MINUTES,
  );
  return (
    <div className="schedule-settings">
      <label className="inline-field">
        {t('buffer.label')}
        <select
          value={turnaroundBufferMinutes}
          disabled={submit.isPending}
          onChange={(event) =>
            submit.mutate({
              type: 'set_turnaround_buffer',
              airline,
              minutes: Number(event.target.value),
            })
          }
        >
          {choices.map((minutes) => (
            <option key={minutes} value={minutes}>
              {t('buffer.value', { count: minutes })}
            </option>
          ))}
        </select>
      </label>
      {report.data && report.data.flightsScheduled > 0 && (
        <span className="hint">
          {t('onTime', {
            rate: formatPercentBp(report.data.onTimeBp, locale),
            count: report.data.flightsCancelled,
          })}
        </span>
      )}
      <p className="hint">
        {t('buffer.hint')} <HelpButton topic="delays" />
      </p>
      {submit.isError && <ErrorNote error={submit.error} />}
    </div>
  );
}

/** One aircraft's week. */
function TimelineRow({ timeline }: { timeline: AircraftTimeline }) {
  const { t } = useTranslation('schedule');
  const submit = useSubmitCommand();
  return (
    <div className="gantt-row" role="row">
      <div className="gantt-label" role="rowheader">
        <strong>
          #{timeline.aircraft} {timeline.aircraftTypeCode}
        </strong>
        <span className="hint">
          {t('utilization', { hours: formatDuration(timeline.utilizationMinutesPerDay) })}
        </span>
        {timeline.rotationMode === 'manual' && (
          <button
            type="button"
            className="link-button"
            onClick={() =>
              submit.mutate({ type: 'set_auto_rotation', aircraft: timeline.aircraft })
            }
          >
            {t('backToAuto')}
          </button>
        )}
      </div>
      <div className="gantt-track" role="cell">
        {Array.from({ length: 6 }, (_, index) => (
          <span
            key={index}
            className="gantt-grid"
            style={{ left: `${((index + 1) / 7) * 100}%` }}
          />
        ))}
        {timeline.legs.flatMap((leg, index) => legBars(leg, index))}
      </div>
    </div>
  );
}

/** Bars of one leg; a leg that crosses Sunday midnight wraps to Monday. */
function legBars(leg: TimelineLeg, index: number) {
  const start = leg.departureMinute % WEEK_MINUTES;
  const length = Math.max(0, leg.arrivalMinute - leg.departureMinute);
  const parts: [number, number][] =
    start + length > WEEK_MINUTES
      ? [
          [start, WEEK_MINUTES - start],
          [0, start + length - WEEK_MINUTES],
        ]
      : [[start, length]];
  const title = `${leg.fromCode} → ${leg.toCode} · ${dayOf(leg.departureMinute)} ${formatClock(leg.departureMinute)}–${formatClock(leg.arrivalMinute)}`;
  return parts.map(([from, width], part) => (
    <span
      key={`${index}-${part}`}
      className="gantt-bar"
      title={title}
      style={{
        left: `${(from / WEEK_MINUTES) * 100}%`,
        width: `${(width / WEEK_MINUTES) * 100}%`,
        background: SERIES_COLORS[leg.route % SERIES_COLORS.length],
      }}
    >
      {leg.toCode}
    </span>
  ));
}

/** Day number (1 = Monday) of a minute of the week, for tooltips. */
function dayOf(minuteOfWeek: number): string {
  return `D${Math.floor((minuteOfWeek % WEEK_MINUTES) / DAY_MINUTES) + 1}`;
}
