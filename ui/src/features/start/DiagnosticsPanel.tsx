import { useMutation, useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { coreApi } from '../../services/coreApi';
import { errorMessage } from '../../services/errorMessage';

/** Turns run by the determinism check; matches the CI check in `sim-cli`. */
const DETERMINISM_TURNS = 60;

/**
 * Collapsible build information and the determinism check, for testers
 * reporting problems.
 */
export function DiagnosticsPanel() {
  const { t } = useTranslation('start');
  const buildInfo = useQuery({ queryKey: ['build-info'], queryFn: coreApi.getBuildInfo });
  const check = useMutation({ mutationFn: () => coreApi.runDeterminismCheck(DETERMINISM_TURNS) });

  return (
    <details className="diagnostics">
      <summary>{t('diagnostics.title')}</summary>
      {buildInfo.data && (
        <p className="hint">
          {t('diagnostics.build', {
            version: buildInfo.data.version,
            os: buildInfo.data.targetOs,
            arch: buildInfo.data.targetArch,
          })}
        </p>
      )}
      <button type="button" onClick={() => check.mutate()} disabled={check.isPending}>
        {check.isPending
          ? t('diagnostics.running')
          : t('diagnostics.run', { turns: DETERMINISM_TURNS })}
      </button>
      {check.data && (
        <>
          <p className="hint">
            {t('diagnostics.finalHash', {
              year: check.data.finalYear,
              month: check.data.finalMonth,
              ms: check.data.elapsedMs,
            })}
          </p>
          <div className="hash">{check.data.finalHash}</div>
        </>
      )}
      {check.isError && <p className="error">{errorMessage(check.error)}</p>}
      <p className="hint">{t('diagnostics.hint')}</p>
    </details>
  );
}
