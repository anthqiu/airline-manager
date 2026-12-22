# AGENTS.md

Guidance for AI coding agents (and human contributors) working in this repository.
Read this file before making any change. `CLAUDE.md` points here.
[CONTRIBUTING.md](CONTRIBUTING.md) explains setup, architecture and common
workflows; this file holds the rules. `README.md` is the page for players: keep
technical content out of it.

## 1. Language policy (mandatory)

**All code, identifiers, comments, doc comments, commit messages, branch names,
PR titles/descriptions, log messages, error messages, test names and files in
this repository MUST be written in English.**

- This applies even when the conversation with the maintainer is in Chinese
  (or any other language). Chat replies may follow the maintainer's language;
  everything written into the repository may not.
- The only exceptions are:
  - Player-facing translated strings inside locale files (e.g. `ui/src/locales/zh-CN/*.json`).
  - Translated READMEs (`docs/readme/README.<language>.md`).
  - Proper names in data files that are genuinely non-English (city names, etc.).
- Do not leave Chinese TODOs, comments or variable names "to translate later".
  If you are given Chinese text to put into code, translate it.

## 2. Design documents

These two documents are the source of truth for *what* to build. They are
written in Chinese; read them, but write code and comments in English.

| Document | Covers |
| --- | --- |
| [Gameplay design: airline operations facts and game design](https://claude.ai/artifact/WHN2ooJPvTaugvpUougZKp) | Game rules: 5-phase monthly turn, airports and slots (seasons of 6 turns, 80% use-it-or-lose-it), fleet and maintenance (C check every 24 turns, D check every 96), route planning, scheduling, service presets, fare ladder and protection, per-system automation, numeric baselines. |
| [Program design document](https://claude.ai/artifact/DcRb6Epa1Qw7DM3bEvACvC) | Technical design: Rust core + Tauri 2 + React, architecture, module layout, data model, the 10-stage turn pipeline, determinism rules, algorithms, save format, modding, performance targets, testing, packaging, milestones. |

If code and a design doc disagree, do not silently pick one. Point out the
conflict in your PR description so the maintainer can decide, and update the
doc or the code accordingly.

Numbers marked as "design assumptions" in the gameplay doc are tuning
placeholders: put them in data files (`data/rules.toml` etc.), never hard-code them.

## 3. Product summary

- Single-player, turn-based airline management sim. **1 turn = 1 month.**
- Sandbox in the spirit of Cities: Skylines / NIMBY Rails: an in-game calendar
  starting at "Year 1, Month 1", an internal economy model, no real-world dates,
  prices, news or network access. Endless by default; challenge scenarios are planned.
- Global map with real geography (Natural Earth coastlines/borders, OurAirports
  airports; both public domain). Airlines use fictional names. Aircraft types use their real names
  and ICAO type designators (maintainer decision, 2026-12-20); keep their
  figures approximate and do not use manufacturer logos or artwork.
- Desktop only: Windows 10/11 (x64, arm64), macOS 12+ (Apple Silicon, Intel),
  Linux (x64, arm64). Alpha builds are unsigned installers on GitHub Releases;
  Steam and the Mac App Store are planned. Open source on GitHub.

## 4. Architecture rules

Stack: **Rust simulation core + Tauri 2 shell + TypeScript/React (Vite) UI.**

1. **No game logic in TypeScript.** The UI only displays data and collects
   player input. Every rule, formula and calculation lives in Rust. This keeps
   the door open for a native UI (Godot via godot-rust, Slint, egui, Qt) later.
2. **The UI talks to the core only through commands and queries.** Every player
   action is a `Command` that is validated and applied by the core. Shared types
   are serde-serialised Rust types; TypeScript types are generated from them
   with `ts-rs` (`pnpm bindings`; CI fails if they are out of date). Never
   hand-write a duplicate TS type.
3. **Simulation crates are pure.** `sim-core` and `sim-ai` must not depend on
   Tauri, and must not do file, network or clock IO. IO belongs in `sim-save`,
   `src-tauri` and `sim-cli`.
4. **Determinism is a hard requirement.** Same save + same seed + same commands
   must give a bit-identical result on every platform:
   - RNG: `rand_chacha::ChaCha8Rng`, one sub-stream per stage derived from
     `save seed + year/month + stage index`. Never use `thread_rng` or any
     time-based seed in simulation code.
   - Use `libm` for `exp`, `pow`, `ln`, etc. Do not call `f64::exp` and friends in simulation code.
   - Iterate in a stable order: `Vec` indexed by ID or `BTreeMap`/`BTreeSet`.
     Never iterate a `HashMap`/`HashSet` where order can affect results.
   - The turn is single-threaded today. If you add parallel work (`rayon`), use it
     only on independent items; sort results by ID
     before merging; sort before summing floats.
   - Money is `i64` in minor units (cents). Never use floats for bookkeeping.
     Demand and share may use `f64` but are rounded before being stored in state.
5. **Data-driven.** All tunable numbers live in `data/` (TOML for rules, CSV for
   cities, airports, aircraft types, seasonality). Do not write such numbers into
   code. The files are compiled into the app and `sim-cli` with `include_str!` and
   passed to `sim-core` as text; nothing is loaded from disk at run time.
   `airports.csv` and `cities.csv` are generated by `tools/data-gen`: change its
   `config.toml`, not the CSV files.
6. **Strongly-typed IDs.** Entities are referenced by newtype integer IDs such
   as `AircraftId(u32)`, never by raw integers or by index into an unrelated collection.
7. **Store builds (planned).** Keep Steam-specific code behind an optional Cargo feature.
   The Mac App Store build is sandboxed: file access goes through Tauri's
   platform data directory or a user-picked folder. No self-updater.

## 5. Repository layout

Cargo workspace + pnpm monorepo:

```
airline-manager/
├── .github/workflows/   # CI, Determinism and Package workflows
├── crates/
│   ├── sim-core/        # World state, commands, turn pipeline, demand, market, ops, finance
│   ├── sim-ai/          # AI airlines and the player's "VP" automation
│   ├── sim-save/        # .airsave (SQLite + zstd) read/write and migrations
│   └── sim-cli/         # Headless runner: balance runs, determinism hashes, benchmarks
├── src-tauri/           # Tauri 2 app: exposes commands/queries, runs turns on a worker thread
├── ui/                  # Vite + React + TypeScript front end
│   └── src/
│       ├── components/  # Reusable presentational components
│       ├── features/    # One folder per screen/feature (routes, fleet, schedule, ...)
│       ├── hooks/       # Shared hooks, including the queries for core data
│       ├── services/    # Calls to the core, error texts, web view behaviour
│       ├── stores/      # Zustand stores (UI state only)
│       ├── bindings/    # Generated TS types from Rust — do not edit by hand
│       └── locales/     # i18next translation files
├── data/                # Base game data (CSV + TOML)
│   └── scenarios/
├── tools/               # data-gen (airports and cities), basemap, icon
├── docs/                # Developer notes (English)
│   └── images/          # Screenshots used by README.md
├── AGENTS.md            # Rules for contributors and AI agents
├── CLAUDE.md            # Points to AGENTS.md
├── CONTRIBUTING.md      # Technical guide for contributors
└── README.md            # Introduction for players
```

## 6. Naming conventions

### Files and folders

| What | Convention | Example |
| --- | --- | --- |
| Rust crates / workspace folders | `kebab-case` | `sim-core`, `sim-cli` |
| Rust source files and modules | `snake_case.rs` | `turn_pipeline.rs`, `slot_holding.rs` |
| React component files | `PascalCase.tsx`, one exported component per file, named after it | `RouteTable.tsx` |
| React hooks | `useCamelCase.ts` | `useRouteList.ts` |
| Other TS files (utils, stores, services) | `camelCase.ts` | `formatMoney.ts`, `turnStore.ts` |
| TS / UI folders | `kebab-case` | `features/route-detail/` |
| Tests (TS) | next to the file, `*.test.ts(x)` | `RouteTable.test.tsx` |
| Tests (Rust) | `#[cfg(test)] mod tests` in the file; integration tests in `crates/<crate>/tests/*.rs` | `tests/determinism.rs` |
| Data files | `snake_case` | `aircraft_types.csv`, `ai_profiles.toml` |
| Locale files | BCP 47 folder + namespace | `locales/en/fleet.json`, `locales/zh-CN/fleet.json` |
| Docs | `kebab-case.md` | `docs/save-format.md` |

### Code objects

**Rust** (follow the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/naming.html)):

| What | Convention | Example |
| --- | --- | --- |
| Types, traits, enums, enum variants | `UpperCamelCase` | `ScheduleTemplate`, `OwnershipKind::DryLease` |
| Functions, methods, variables, fields, modules | `snake_case` | `advance_month`, `load_factor` |
| Constants and statics | `SCREAMING_SNAKE_CASE` | `MAX_TURNAROUND_MINUTES` |
| ID newtypes | `<Entity>Id` | `AirportId`, `RouteId` |
| Conversions | `as_` (cheap borrow), `to_` (costly), `into_` (consuming) | `to_cents()` |
| Fallible constructors / parsers | `try_` prefix or return `Result` | `try_from_csv_row` |

**TypeScript / React:**

| What | Convention | Example |
| --- | --- | --- |
| Components, types, interfaces, enums | `PascalCase` | `RouteTable`, `TurnReportView` |
| Functions, variables, object properties | `camelCase` | `formatMoney`, `loadFactor` |
| Hooks | `use` + `PascalCase` | `useFleetQuery` |
| Module-level constants | `SCREAMING_SNAKE_CASE` | `DEFAULT_PAGE_SIZE` |
| Booleans | `is` / `has` / `can` / `should` prefix | `isGrounded`, `hasSlot` |
| Event handlers / props | `handleX` inside, `onX` as prop | `onSubmit={handleSubmit}` |
| No `I` prefix on interfaces, no Hungarian notation. | | |

**Domain vocabulary.** Use one English term per concept everywhere (Rust, TS,
data files, docs): `airline`, `airport`, `city`, `aircraft`, `aircraft_type`,
`route`, `flight`, `leg`, `slot`, `base`, `hub`, `bank` (flight wave), `fare`,
`fare_class`, `load_factor`, `turn` (one month), `season` (slot season),
`c_check`, `d_check`, `vp` (hired AI manager), `property`, `scenario`. Use IATA codes in data, not names, as airport keys.
Units go in the name when not obvious: `distance_km`, `block_minutes`,
`fuel_kg_per_hour`, `price_cents`.

## 7. Comment and documentation conventions

Write comments that can generate API documentation. Comments explain **why**
and **units/invariants**; the code shows *what*.

### Rust — rustdoc (`cargo doc`)

- `//!` at the top of every crate (`lib.rs`) and every module file: what it is
  for and how it fits into the turn pipeline.
- `///` on every public item (`pub` struct, enum, variant, field, fn, trait, const).
  `#![warn(missing_docs)]` is enabled in the library crates and `src-tauri`. The only
  exception is structs that mirror a data file, whose keys are documented there.
- First line: one-sentence summary. Then use these Markdown sections when they apply:
  `# Arguments`, `# Returns`, `# Errors`, `# Panics`, `# Determinism`, `# Examples`.
- Doc examples must compile (they run as doctests).
- Link related items with intra-doc links: [`World`], [`Command::OpenRoute`].
- Reference the design doc section when implementing a rule from it.

```rust
/// Computes monthly passenger demand for one city pair.
///
/// Applies the cached annual gravity baseline, then the seasonal,
/// event and fare-elasticity multipliers. See the gameplay design doc,
/// "Demand" section.
///
/// # Arguments
/// * `pair` - The ordered city pair; demand is directional.
/// * `month` - In-game month (1-12), used for the seasonal curve.
///
/// # Returns
/// Business and leisure demand in passengers per month, rounded down.
///
/// # Determinism
/// Uses `libm::exp`; no RNG.
pub fn market_demand(pair: CityPair, month: u8) -> Demand { /* ... */ }
```

### TypeScript — TSDoc (TypeDoc)

- `/** ... */` TSDoc block on every exported function, component, hook, type
  and store. Use `@param`, `@returns`, `@throws`, `@example`, `@remarks`,
  `@see`, `@deprecated`. Do not repeat TypeScript types in tags.
- Components: describe what the component shows and document each prop on
  the props type.
- Generated files in `ui/src/bindings/` get their docs from the Rust source,
  so document the Rust type, not the generated file.

```ts
/**
 * Formats an amount of money stored in minor units for display.
 *
 * @param cents - Amount in minor units (cents), as sent by the core.
 * @param locale - BCP 47 locale used for grouping and the currency symbol.
 * @returns A localised string such as "$1,234.56".
 */
export function formatMoney(cents: bigint, locale: string): string { /* ... */ }
```

### Data files

- TOML: a `#` comment above each key or table stating meaning, unit and valid range.
- CSV: a header row with `snake_case` column names including units; document
  columns in `docs/data-format.md`.

### General

- `TODO(<github-handle>): ...` or `FIXME: ...` with a reason; link an issue when one exists.
- No commented-out code in commits.
- Keep comments up to date: a wrong comment is worse than none.

## 8. Code style and tooling

- Rust: stable toolchain (1.88 or newer), edition 2024. `cargo fmt --all --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` must pass.
  No `unwrap()`/`expect()` in non-test simulation code; return `Result` with a typed error (`thiserror`).
- TypeScript: `strict` mode, ESLint + Prettier, no `any` without a comment explaining why.
  `tsc -b`, `lint` and `format:check` must pass in `ui/`.
- UI text: every string comes from the locale files, with the same keys in every
  language in `LANGUAGES` (`ui/src/i18n.ts`). Plural forms follow each language's own rules.
- In-game help: a new or changed system needs its manual topic updated (`manual.json`,
  `manualTopics.ts`), a tour step if it is a major one, and an entry in `errorHelp.ts` for each
  new command error. Quote rule figures through `ManualFacts`, never as typed numbers.
- Package manager: `pnpm`.
- Logging: `tracing` in Rust. No `println!` in library crates.

## 9. Testing

Match the test plan in the program design doc:

- Unit tests (`cargo test`) for formulas and edge cases.
- Property tests (`proptest`) for invariants: passengers ≤ seats × (1 + overbooking),
  cash delta = revenue − cost, aircraft location continuity, shares sum to 1.
- Snapshot tests (`insta`) for fixed-seed turn reports.
- Balance tests (`crates/sim-core/tests/balance.rs`) for the profitability targets.
- Determinism: CI runs the US hub scenario in `sim-cli` for 60 turns on six OS and CPU combinations and
  compares the per-turn state hashes.
- UI: Vitest + Testing Library. End-to-end tests with Playwright are planned; until then, try UI
  changes in the running app.

Any change to simulation code must keep the determinism test green. If a
snapshot changes, say why in the PR.

## 10. Git and PRs

- Commit messages: [Conventional Commits](https://www.conventionalcommits.org/) in English,
  e.g. `feat(sim-core): add slot season rollover`, `fix(ui): keep route table sort on refresh`.
- One logical change per PR. Describe what changed, why, and how it was tested.
- `main` keeps the version `0.0.0`. Only a `release/x.y` branch sets a real version, and that
  change is never merged back (see `CONTRIBUTING.md`).
- Do not commit generated build output, save files or secrets.
- The project is licensed under GPL-3.0 (see `LICENSE`). Only add dependencies
  and data with compatible licenses. Record data sources and their licenses in `README.md`, and in the
  start screen's attribution line (`common:attribution`) where the license asks for it.
