import { useMutation, useQueryClient } from '@tanstack/react-query';
import { ask, open, save } from '@tauri-apps/plugin-dialog';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { SaveSummary } from '../../bindings/SaveSummary';
import { useSaves, useStartGame } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { coreApi } from '../../services/coreApi';
import { errorMessage } from '../../services/errorMessage';

/** File type filter of the native save and open dialogs. */
const SAVE_FILTER = { name: 'Airline Manager', extensions: ['airsave'] };

/** The name a save is shown under: "Autosave" or its file name without extension. */
function displayName(save: SaveSummary, autosaveLabel: string): string {
  return save.isAutosave ? autosaveLabel : save.fileName.replace(/\.airsave$/, '');
}

/**
 * Lists the save files, newest first, with load, export and delete buttons,
 * and imports save files from elsewhere.
 *
 * @remarks
 * Export and import use the system's file dialogs, which is also how the
 * sandboxed Mac App Store build gets access to a folder the player picks.
 * Deleting asks for confirmation in a native dialog.
 */
export function SaveList() {
  const { t } = useTranslation('start');
  const locale = useLocale();
  const client = useQueryClient();
  const saves = useSaves();
  const startGame = useStartGame();
  const [message, setMessage] = useState<string | null>(null);
  const refresh = () => client.invalidateQueries({ queryKey: ['saves'] });

  const deleteSave = useMutation({
    mutationFn: async (target: SaveSummary) => {
      const isConfirmed = await ask(
        t('deleteMessage', { name: displayName(target, t('autosave')) }),
        {
          title: t('deleteTitle'),
          kind: 'warning',
          okLabel: t('delete'),
          cancelLabel: t('common:cancel'),
        },
      );
      if (isConfirmed) {
        await coreApi.deleteSave(target.fileName);
      }
    },
    onSuccess: refresh,
  });
  const exportSave = useMutation({
    mutationFn: async (target: SaveSummary) => {
      const destination = await save({ defaultPath: target.fileName, filters: [SAVE_FILTER] });
      return destination ? coreApi.exportSave(target.fileName, destination) : null;
    },
    onSuccess: (path) => path && setMessage(t('exported', { path })),
  });
  const importSave = useMutation({
    mutationFn: async () => {
      const source = await open({ multiple: false, directory: false, filters: [SAVE_FILTER] });
      return source ? coreApi.importSave(source) : null;
    },
    onSuccess: async (fileName) => {
      if (fileName) {
        setMessage(t('imported', { fileName }));
        await refresh();
      }
    },
  });

  const importButton = (
    <div className="button-row save-actions">
      <button type="button" disabled={importSave.isPending} onClick={() => importSave.mutate()}>
        {t('import')}
      </button>
    </div>
  );
  const feedback = (
    <>
      {message && <p className="hint">{message}</p>}
      {[startGame, deleteSave, exportSave, importSave].map(
        (mutation, index) =>
          mutation.isError && (
            <p key={index} className="error">
              {errorMessage(mutation.error)}
            </p>
          ),
      )}
    </>
  );

  if (saves.isPending) {
    return <p className="hint">{t('common:loading')}</p>;
  }
  if (saves.isError) {
    return <p className="error">{errorMessage(saves.error)}</p>;
  }
  if (saves.data.length === 0) {
    return (
      <>
        <p className="empty">{t('noSaves')}</p>
        {importButton}
        {feedback}
      </>
    );
  }
  const dateFormat = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' });
  return (
    <>
      <ul className="save-list">
        {saves.data.map((entry) => (
          <li key={entry.fileName}>
            <div className="save-info">
              <strong>{entry.airlineName}</strong>
              <span>{t('common:gameDate', entry.date)}</span>
              <span className="hint">
                {displayName(entry, t('autosave'))} ·{' '}
                {dateFormat.format(new Date(entry.savedAtUnixSeconds * 1000))}
              </span>
            </div>
            <div className="button-row">
              <button
                type="button"
                className="primary"
                disabled={startGame.isPending}
                onClick={() => startGame.mutate({ kind: 'load', fileName: entry.fileName })}
              >
                {t('load')}
              </button>
              <button
                type="button"
                disabled={exportSave.isPending}
                onClick={() => exportSave.mutate(entry)}
              >
                {t('export')}
              </button>
              <button
                type="button"
                disabled={deleteSave.isPending}
                onClick={() => deleteSave.mutate(entry)}
              >
                {t('delete')}
              </button>
            </div>
          </li>
        ))}
      </ul>
      {importButton}
      {feedback}
    </>
  );
}
