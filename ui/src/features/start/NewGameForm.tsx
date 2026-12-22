import { type FormEvent, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import type { EventFrequency } from '../../bindings/EventFrequency';
import type { ScenarioSummary } from '../../bindings/ScenarioSummary';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { useScenarios, useStartGame } from '../../hooks/gameQueries';
import { hasSeenTour } from '../../services/tourMemory';
import { EVENT_FREQUENCIES } from '../economy/eventFrequencies';
import { HomeBasePicker } from './HomeBasePicker';

/** Longest airline name the form accepts. */
const MAX_NAME_LENGTH = 40;

/**
 * Form to start a new game: scenario, and for sandbox scenarios the
 * airline's name and home base.
 */
export function NewGameForm() {
  const { t } = useTranslation('start');
  const scenarios = useScenarios();
  const [scenarioKey, setScenarioKey] = useState<string | null>(null);

  if (scenarios.isPending) {
    return <p className="hint">{t('common:loading')}</p>;
  }
  if (scenarios.isError) {
    return <ErrorNote error={scenarios.error} />;
  }
  const scenario = scenarios.data.find((s) => s.key === scenarioKey) ?? scenarios.data[0];
  return (
    <div className="new-game">
      <fieldset className="scenario-list">
        <legend>{t('scenario')}</legend>
        {scenarios.data.map((s) => (
          <label key={s.key} className={s.key === scenario.key ? 'choice selected' : 'choice'}>
            <input
              type="radio"
              name="scenario"
              value={s.key}
              checked={s.key === scenario.key}
              onChange={() => setScenarioKey(s.key)}
            />
            <span className="choice-title">
              {t(`scenarios.${s.key}.name`, { defaultValue: s.name })}
            </span>
            <span className="choice-text">
              {t(`scenarios.${s.key}.description`, { defaultValue: s.description })}
            </span>
          </label>
        ))}
      </fieldset>
      <StartForm key={scenario.key} scenario={scenario} />
    </div>
  );
}

/** The airline choices and start button for one scenario. */
function StartForm({ scenario }: { scenario: ScenarioSummary }) {
  const { t } = useTranslation('start');
  const startGame = useStartGame();
  const [name, setName] = useState(scenario.defaultAirlineName);
  const [homeBase, setHomeBase] = useState<AirportId>(scenario.defaultHomeBase);
  const [rivals, setRivals] = useState(Math.max(1, scenario.defaultAiAirlines));
  const [hasRivals, setHasRivals] = useState(scenario.defaultAiAirlines > 0);
  const [wantsTour, setWantsTour] = useState(() => !hasSeenTour());
  const [events, setEvents] = useState<EventFrequency>('normal');

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    startGame.mutate({
      kind: 'new',
      wantsTour,
      scenario: scenario.key,
      choices: {
        ...(scenario.customStart
          ? { airlineName: name.trim() || null, homeBase }
          : { airlineName: null, homeBase: null }),
        aiAirlines: hasRivals ? rivals : 0,
        randomEvents: events,
      },
    });
  };

  return (
    <form onSubmit={handleSubmit} className="form">
      {scenario.customStart ? (
        <>
          <label className="field">
            <span>{t('airlineName')}</span>
            <input
              value={name}
              maxLength={MAX_NAME_LENGTH}
              onChange={(event) => setName(event.target.value)}
            />
          </label>
          <HomeBasePicker value={homeBase} onChange={setHomeBase} />
        </>
      ) : (
        <p className="hint">{t('fixedStart')}</p>
      )}
      <fieldset className="rivals-field">
        <legend>{t('rivals.label')}</legend>
        <label className="inline-field">
          <input
            type="range"
            min={1}
            max={scenario.maxAiAirlines}
            value={rivals}
            disabled={!hasRivals}
            onChange={(event) => setRivals(Number(event.target.value))}
          />
          <output>{hasRivals ? t('rivals.count', { count: rivals }) : t('rivals.none')}</output>
        </label>
        <label className="inline-field">
          <input
            type="checkbox"
            checked={!hasRivals}
            onChange={(event) => setHasRivals(!event.target.checked)}
          />
          {t('rivals.sandbox')}
        </label>
        <p className="hint">
          {t('rivals.hint')} <HelpButton topic="competitors" />
        </p>
      </fieldset>
      <label className="field">
        <span>{t('events.label')}</span>
        <select
          value={events}
          onChange={(event) => setEvents(event.target.value as EventFrequency)}
        >
          {EVENT_FREQUENCIES.map((f) => (
            <option key={f} value={f}>
              {t(`economy:events.frequencyOption.${f}`)}
            </option>
          ))}
        </select>
        <span className="hint">
          {t('events.hint')} <HelpButton topic="events" />
        </span>
      </label>
      <label className="checkbox-field">
        <input
          type="checkbox"
          checked={wantsTour}
          onChange={(event) => setWantsTour(event.target.checked)}
        />
        <span>{t('tour')}</span>
      </label>
      {startGame.isError && <ErrorNote error={startGame.error} />}
      <button type="submit" className="primary" disabled={startGame.isPending}>
        {startGame.isPending ? t('starting') : t('start')}
      </button>
    </form>
  );
}
