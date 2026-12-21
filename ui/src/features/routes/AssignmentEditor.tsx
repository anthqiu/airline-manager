import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { ConfigOption } from '../../bindings/ConfigOption';
import type { RouteAssignment } from '../../bindings/RouteAssignment';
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
};

/**
 * Picks the aircraft configurations that fly a route and how often each
 * does. A type with two cabin layouts is two configurations. Each one is a
 * card: its name, one figure per line, then the weekly round trips field.
 * The add menu lists the whole fleet but only enables configurations whose
 * range covers the route and whose aircraft still have time for it; nothing
 * is picked until the player chooses.
 */
export function AssignmentEditor({ options, value, onChange }: AssignmentEditorProps) {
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

  const setTrips = (index: number, trips: number) =>
    onChange(
      value.map((a, i) =>
        i === index
          ? { ...a, weeklyRoundTrips: Math.min(MAX_WEEKLY_ROUND_TRIPS, Math.max(1, trips || 1)) }
          : a,
      ),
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
          {options.length === 0 ? t('assignments.noOptions') : t('assignments.noneFree')}
        </p>
      )}
    </div>
  );
}
