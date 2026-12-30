// @vitest-environment jsdom
import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import '../../i18n';
import { DepartureHoursChart } from './DepartureHoursChart';

describe('DepartureHoursChart', () => {
  it('draws a bar per hour and names the busiest one', () => {
    const hours = Array.from({ length: 24 }, () => 0);
    hours[7] = 40;
    hours[17] = 20;
    const { container } = render(<DepartureHoursChart airport="EWR" departuresByHour={hours} />);
    expect(screen.getByRole('img').getAttribute('aria-label')).toContain('07:00');
    const bars = container.querySelectorAll<HTMLElement>('.departure-bar');
    expect(bars).toHaveLength(24);
    expect(bars[7]?.style.height).toBe('100%');
    expect(bars[17]?.style.height).toBe('50%');
  });

  it('shows nothing without departures', () => {
    const { container } = render(<DepartureHoursChart airport="EWR" departuresByHour={[]} />);
    expect(container.innerHTML).toBe('');
  });
});
