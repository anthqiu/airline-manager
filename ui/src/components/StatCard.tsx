import type { ReactNode } from 'react';

/** Props of {@link StatCard}. */
export type StatCardProps = {
  /** What the number is. */
  label: string;
  /** The formatted number. */
  value: ReactNode;
  /** A smaller line under the value, e.g. the change from last month. */
  detail?: ReactNode;
  /** Colour of the value. */
  tone?: 'positive' | 'negative' | 'warning';
};

/** A labelled headline number, used on the report and finance screens. */
export function StatCard({ label, value, detail, tone }: StatCardProps) {
  return (
    <div className="stat-card">
      <div className="stat-label">{label}</div>
      <div className={tone ? `stat-value tone-${tone}` : 'stat-value'}>{value}</div>
      {detail !== undefined && <div className="stat-detail">{detail}</div>}
    </div>
  );
}
