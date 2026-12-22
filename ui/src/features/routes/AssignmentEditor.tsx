import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { ConfigOption } from '../../bindings/ConfigOption';
import type { RouteAssignment } from '../../bindings/RouteAssignment';
import { HelpButton } from '../../components/HelpButton';
import { formatDuration } from '../../utils/format';
import { configLabel } from '../fleet/configLabel';
import { defaultAssignment, unavailability } from './assignments';

/** Most weekly round trips one configuration can be given on a route. */
const MAX_WEEKLY_ROUND_TRIPS = 70;

/** Props of {@link AssignmentEditor}. */
export type AssignmentEditorProps = {
  /**
   * Every configuration in the fleet plus those already flying the route,
   * with the core's range and spare-time check for it.
   */
  options: ConfigOption[];
  /** The configurations flying the route and their weekly round trips. */
  value: RouteAssignment[];
  /** Called with the changed list. */
  onChange: (value: RouteAssignment[]) => void;
  /** Lowest and highest fare factor of a configuration, if known. Unit: basis points. */
  fareFactorBandBp?: [number, number];
};

/**
 * Picks the aircraft configurations that fly a route and how often each
 * does. A type with two cabin layouts is two configurations. Each one is a
 * card: its name, one figure per line, then the weekly round trips field.
 * The add menu lists the whole fleet but only enables configurations whose
 * range covers the route and whose aircraft still have time for it; nothing
 * is picked until the player chooses.
 */
export function AssignmentEditor({
  options,
  value,
  onChange,
  fareFactorBandBp,
}: AssignmentEditorProps) {
  const { t } = useTranslation('routes');
  const keyOf = (config: RouteAssignment['config']) => JSON.stringify(config);
  const optionOf = (config: RouteAssignment['config']) =>
    options.find((o) => keyOf(o.config.config) === keyOf(config));
  const unused = options.filter(
    (o) => !value.some((a) => keyOf(a.config) === keyOf(o.config.config)),
  );
  const selectable = unused.filter((o) => unavailability(o) === null);
  const [picked, setPicked] = useState('');
  const toAdd = selectable.find((o) => keyOf(o.config.config) === picked);

  const clampTrips = (trips: number) => Math.min(MAX_WEEKLY_ROUND_TRIPS, Math.max(1, trips || 1));
  const update = (index: number, change: (a: RouteAssignment) => RouteAssignment) =>
    onChange(value.map((a, i) => (i === index ? change(a) : a)));
  const setTrips = (index: number, trips: number) =>
    update(index, (a) => ({ ...a, weeklyRoundTrips: clampTrips(trips) }));
  const setSeasonal = (index: number, isSeasonal: boolean) =>
    update(index, (a) => {
      const yearRound: RouteAssignment = {
        config: a.config,
        weeklyRoundTrips: a.weeklyRoundTrips,
        ...(a.fareFactorBp !== undefined ? { fareFactorBp: a.fareFactorBp } : {}),
      };
      return isSeasonal
        ? { ...yearRound, seasonal: { summer: a.weeklyRoundTrips, winter: a.weeklyRoundTrips } }
        : yearRound;
    });
  const setFareFactor = (index: number, percent: number) =>
    update(index, (a) => {
      const plain: RouteAssignment = {
        config: a.config,
        weeklyRoundTrips: a.weeklyRoundTrips,
        ...(a.seasonal ? { seasonal: a.seasonal } : {}),
      };
      return percent > 0 && percent !== 100
        ? { ...plain, fareFactorBp: Math.round(percent * 100) }
        : plain;
    });
  const showsFareFactor = value.length > 1 || value.some((a) => a.fareFactorBp !== undefined);
  const setSeasonTrips = (index: number, season: 'summer' | 'winter', trips: number) =>
    update(index, (a) =>
      a.seasonal ? { ...a, seasonal: { ...a.seasonal, [season]: clampTrips(trips) } } : a,
    );

  const optionLabel = (option: ConfigOption) => {
    const config = configLabel(option.config, t);
    const reason = unavailability(option);
    return reason === null
      ? t('assignments.option', {
          config,
          available: option.available,
          spare: option.spareRoundTrips,
        })
      : t(`assignments.optionDisabled.${reason}`, { config, available: option.available });
  };

  return (
    <div className="assignment-editor">
      {value.length === 0 && <p className="hint">{t('assignments.empty')}</p>}
      {value.map((assignment, index) => {
        const option = optionOf(assignment.config);
        return (
          <div key={keyOf(assignment.config)} className="assignment-card">
            <div className="assignment-head">
              <strong>{option ? configLabel(option.config, t) : '?'}</strong>
              <button
                type="button"
                className="icon-button"
                aria-label={t('assignments.remove')}
                onClick={() => onChange(value.filter((_, i) => i !== index))}
              >
                ×
              </button>
            </div>
            {option && (
              <ul className="assignment-stats hint">
                <li>{t('assignments.inService', { count: option.available })}</li>
                <li>
                  {t('assignments.block', {
                    block: option.blockMinutes.map(formatDuration).join(' + '),
                  })}
                </li>
                <li>
                  {t('assignments.perAircraft', { trips: option.roundTripsPerAircraftPerWeek })}
                </li>
                <li>{t('assignments.spare', { trips: option.spareRoundTrips })}</li>
              </ul>
            )}
            {assignment.seasonal ? (
              (['summer', 'winter'] as const).map((season) => (
                <label className="stacked-field" key={season}>
                  <span>{t(`assignments.seasonTrips.${season}`)}</span>
                  <input
                    type="number"
                    min={1}
                    max={MAX_WEEKLY_ROUND_TRIPS}
                    value={assignment.seasonal?.[season] ?? 1}
                    onChange={(event) => setSeasonTrips(index, season, Number(event.target.value))}
                  />
                </label>
              ))
            ) : (
              <label className="stacked-field">
                <span>{t('assignments.trips')}</span>
                <input
                  type="number"
                  min={1}
                  max={MAX_WEEKLY_ROUND_TRIPS}
                  value={assignment.weeklyRoundTrips}
                  onChange={(event) => setTrips(index, Number(event.target.value))}
                />
              </label>
            )}
            {showsFareFactor && (
              <label className="stacked-field" title={t('assignments.fareFactorHint')}>
                <span>{t('assignments.fareFactor')}</span>
                <input
                  type="number"
                  step={5}
                  min={fareFactorBandBp ? fareFactorBandBp[0] / 100 : undefined}
                  max={fareFactorBandBp ? fareFactorBandBp[1] / 100 : undefined}
                  value={(assignment.fareFactorBp ?? 10000) / 100}
                  onChange={(event) => setFareFactor(index, Number(event.target.value))}
                />
              </label>
            )}
            <label className="checkbox-field" title={t('assignments.seasonalHint')}>
              <input
                type="checkbox"
                checked={assignment.seasonal !== undefined}
                onChange={(event) => setSeasonal(index, event.target.checked)}
              />
              <span>{t('assignments.seasonal')}</span>
              <HelpButton topic="seasonal_schedules" />
            </label>
          </div>
        );
      })}
      {unused.length > 0 && (
        <div className="button-row">
          <select
            aria-label={t('assignments.pick')}
            value={toAdd ? picked : ''}
            onChange={(event) => setPicked(event.target.value)}
          >
            <option value="" disabled>
              {t('assignments.placeholder')}
            </option>
            {unused.map((option) => (
              <option
                key={keyOf(option.config.config)}
                value={keyOf(option.config.config)}
                disabled={unavailability(option) !== null}
              >
                {optionLabel(option)}
              </option>
            ))}
          </select>
          <button
            type="button"
            disabled={!toAdd}
            onClick={() => {
              if (!toAdd) return;
              onChange([...value, defaultAssignment(toAdd)]);
              setPicked('');
            }}
          >
            {t('assignments.add')}
          </button>
        </div>
      )}
      {selectable.length === 0 && value.length === 0 && (
        <p className="hint">
          {options.length === 0 ? t('assignments.noOptions') : t('assignments.noneFree')}{' '}
          <HelpButton topic={options.length === 0 ? 'fix_range' : 'fix_schedule'} />
        </p>
      )}
    </div>
  );
}
