import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { LanguageSelect } from '../../components/LanguageSelect';
import { useUiStore } from '../../stores/uiStore';
import { DiagnosticsPanel } from './DiagnosticsPanel';
import { NewGameForm } from './NewGameForm';
import { SaveList } from './SaveList';

/**
 * The first screen: start a new game or load a save, plus build diagnostics
 * and the interface language in the top-right corner.
 */
export function StartScreen() {
  const { t } = useTranslation('start');
  const openManual = useUiStore((s) => s.openManual);
  const [tab, setTab] = useState<'new' | 'load'>('new');

  return (
    <main className="start-screen">
      <div className="start-corner">
        <button type="button" onClick={() => openManual()}>
          {t('manual:open')}
        </button>
        <LanguageSelect />
      </div>
      <div className="start-card">
        <h1>{t('common:appTitle')}</h1>
        <p className="subtitle">{t('tagline')}</p>
        <div className="segmented" role="tablist">
          {(['new', 'load'] as const).map((option) => (
            <button
              key={option}
              type="button"
              role="tab"
              aria-selected={tab === option}
              aria-pressed={tab === option}
              onClick={() => setTab(option)}
            >
              {t(`tabs.${option}`)}
            </button>
          ))}
        </div>
        {tab === 'new' ? <NewGameForm /> : <SaveList />}
      </div>
      <DiagnosticsPanel />
      <div className="attribution">{t('common:attribution')}</div>
    </main>
  );
}
