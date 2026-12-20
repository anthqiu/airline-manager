import { type FormEvent, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import type { ScenarioSummary } from '../../bindings/ScenarioSummary';
import { useScenarios, useStartGame } from '../../hooks/gameQueries';
import { errorMessage } from '../../services/errorMessage';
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
    return <p className="error">{errorMessage(scenarios.error)}</p>;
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
            <span className="choice-title">{s.name}</span>
            <span className="choice-text">{s.description}</span>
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

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    startGame.mutate({
      kind: 'new',
      scenario: scenario.key,
      choices: scenario.customStart
        ? { airlineName: name.trim() || null, homeBase }
        : { airlineName: null, homeBase: null },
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
      {startGame.isError && <p className="error">{errorMessage(startGame.error)}</p>}
      <button type="submit" className="primary" disabled={startGame.isPending}>
        {startGame.isPending ? t('starting') : t('start')}
      </button>
    </form>
  );
}
