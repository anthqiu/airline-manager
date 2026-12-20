import { invoke, isTauri } from '@tauri-apps/api/core';
import type { BuildInfo } from '../bindings/BuildInfo';
import type { DeterminismReport } from '../bindings/DeterminismReport';
import type { RouteNetwork } from '../bindings/RouteNetwork';

/**
 * Typed wrappers around the Tauri commands exposed by `src-tauri`.
 *
 * @remarks
 * This module is the only place that calls `invoke`. Each wrapper's name and
 * arguments match the Rust command in `src-tauri/src/commands.rs`; result
 * types are generated from Rust into `../bindings/`.
 */
export const coreApi = {
  /** @returns Whether the page runs inside the Tauri desktop shell. */
  isAvailable(): boolean {
    return isTauri();
  },

  /** @returns The version and platform of the running build. */
  getBuildInfo(): Promise<BuildInfo> {
    return invoke<BuildInfo>('get_build_info');
  },

  /** @returns The player's route network to draw on the map. */
  getRouteNetwork(): Promise<RouteNetwork> {
    return invoke<RouteNetwork>('get_route_network');
  },

  /**
   * Runs the starting scenario and returns its final state hash.
   *
   * @param turns - Number of monthly turns to simulate (1-1200).
   * @throws The core's error message if `turns` is out of range.
   */
  runDeterminismCheck(turns: number): Promise<DeterminismReport> {
    return invoke<DeterminismReport>('run_determinism_check', { turns });
  },
};
