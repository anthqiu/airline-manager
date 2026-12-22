import { type FormEvent, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { ServiceItem } from '../../bindings/ServiceItem';
import type { ServicePresetRow } from '../../bindings/ServicePresetRow';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { useCompetitors, useServiceOverview, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { formatCount, formatMoney } from '../../utils/format';
import { presetName } from './useServicePresetLabel';

/**
 * The Service screen: the player's service presets side by side, one
 * column per preset and one row per service item. Changing a level, a name,
 * or deleting a preset queues a command; the score, cost and extra revenue
 * rows come from the core.
 */
export function ServiceScreen() {
  const { t } = useTranslation('service');
  const locale = useLocale();
  const overview = useServiceOverview();
  const competitors = useCompetitors();
  const submit = useSubmitCommand();
  const [newName, setNewName] = useState('');
  const player = competitors.data?.find((c) => c.isSelf)?.airline;

  if (!overview.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  const data = overview.data;
  const presets = data.presets;
  const canAdd = presets.length < data.maxPresets;

  const save = (row: ServicePresetRow, levels: Record<string, string>, name = row.name) => {
    if (player !== undefined) {
      submit.mutate({ type: 'save_service_preset', airline: player, preset: row.id, name, levels });
    }
  };
  const remove = (row: ServicePresetRow) => {
    if (player !== undefined) {
      submit.mutate({ type: 'delete_service_preset', airline: player, preset: row.id });
    }
  };
  const handleCreate = (event: FormEvent) => {
    event.preventDefault();
    const standard = presets.find((p) => p.builtin === 'standard');
    if (player !== undefined && newName.trim() !== '') {
      submit.mutate({
        type: 'save_service_preset',
        airline: player,
        preset: null,
        name: newName,
        levels: standard?.levels ?? {},
      });
      setNewName('');
    }
  };
  const money = (cents: number) => formatMoney(cents, locale);
  const levelLabel = (item: ServiceItem, key: string) => t(`levels.${item.key}.${key}`, key);

  return (
    <section className="page">
      <header className="screen-header">
        <h1>
          {t('title')} <HelpButton topic="service" />
        </h1>
      </header>
      <p className="hint">{t('intro')}</p>
      <div className="table-scroll">
        <table className="data-table service-matrix" aria-label={t('title')}>
          <thead>
            <tr>
              <th scope="col">{t('preset')}</th>
              {presets.map((row) => (
                <th key={row.id} scope="col">
                  {row.builtin ? (
                    <span>
                      {presetName(row, t)}
                      {row.isEdited && <span className="chip">{t('edited')}</span>}
                    </span>
                  ) : (
                    <input
                      key={row.name}
                      className="preset-name"
                      defaultValue={row.name}
                      maxLength={data.maxNameChars}
                      aria-label={t('rename', { name: row.name })}
                      onBlur={(event) => {
                        const name = event.target.value.trim();
                        if (name !== '' && name !== row.name) {
                          save(row, row.levels, name);
                        }
                      }}
                    />
                  )}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {data.items.map((item) => (
              <tr key={item.key}>
                <th scope="row" title={t(`itemHints.${item.key}`, '')}>
                  {t(`items.${item.key}`, item.key)}
                </th>
                {presets.map((row) => (
                  <td key={row.id}>
                    <select
                      value={row.levels[item.key]}
                      disabled={submit.isPending}
                      aria-label={t('levelOf', {
                        item: t(`items.${item.key}`),
                        preset: presetName(row, t),
                      })}
                      onChange={(event) =>
                        save(row, { ...row.levels, [item.key]: event.target.value })
                      }
                    >
                      {item.levels.map((level) => (
                        <option key={level.key} value={level.key}>
                          {levelLabel(item, level.key)}
                        </option>
                      ))}
                    </select>
                  </td>
                ))}
              </tr>
            ))}
            <tr className="effect-row">
              <th scope="row">{t('score')}</th>
              {presets.map((row) => (
                <td key={row.id} className="numeric">
                  {formatCount(row.effect.score, locale)}
                </td>
              ))}
            </tr>
            <tr className="effect-row">
              <th scope="row">{t('cost')}</th>
              {presets.map((row) => (
                <td key={row.id} className="numeric">
                  {money(row.effect.serviceCentsPerPassenger)}
                </td>
              ))}
            </tr>
            <tr className="effect-row">
              <th scope="row">{t('ancillary')}</th>
              {presets.map((row) => (
                <td key={row.id} className="numeric">
                  {money(row.effect.ancillaryCentsPerPassenger)}
                </td>
              ))}
            </tr>
            <tr className="effect-row">
              <th scope="row">{t('routes')}</th>
              {presets.map((row) => (
                <td key={row.id} className="numeric">
                  {formatCount(row.routes, locale)}
                  {row.defaultFor.map((c) => (
                    <span key={c} className="chip" title={t('defaultFor')}>
                      {t(`common:routeClass.${c}`)}
                    </span>
                  ))}
                </td>
              ))}
            </tr>
            <tr>
              <th scope="row" />
              {presets.map((row) => {
                const isInUse = row.routes > 0 || row.defaultFor.length > 0;
                return (
                  <td key={row.id}>
                    {row.builtin ? (
                      row.isEdited && (
                        <button
                          type="button"
                          disabled={submit.isPending}
                          onClick={() => remove(row)}
                        >
                          {t('reset')}
                        </button>
                      )
                    ) : (
                      <button
                        type="button"
                        disabled={submit.isPending || isInUse}
                        title={isInUse ? t('inUse') : undefined}
                        onClick={() => remove(row)}
                      >
                        {t('delete')}
                      </button>
                    )}
                  </td>
                );
              })}
            </tr>
          </tbody>
        </table>
      </div>
      <form className="hub-add" onSubmit={handleCreate}>
        <label>
          {t('newLabel')}{' '}
          <input
            value={newName}
            maxLength={data.maxNameChars}
            placeholder={t('newPlaceholder')}
            disabled={!canAdd}
            onChange={(event) => setNewName(event.target.value)}
          />
        </label>
        <button type="submit" disabled={!canAdd || newName.trim() === '' || submit.isPending}>
          {t('create')}
        </button>
        <span className="hint">{t('limit', { count: presets.length, max: data.maxPresets })}</span>
      </form>
      <p className="hint">{t('costHint')}</p>
      {submit.isError && <ErrorNote error={submit.error} />}
    </section>
  );
}
