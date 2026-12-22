# Contributing to Airline Manager

This guide explains how the game is built and how to change it. For what the game is and how to install it, see the
[README](README.md).

Every contribution also follows [AGENTS.md](AGENTS.md). It is the full rule book for people and AI coding agents:
architecture rules, naming, comments, testing and Git. The rules that matter most:

- Everything in the repository is written in **English**, except the translated strings in locale files
  and the translated READMEs.
- **No game logic in the front end.** Rules and formulas live in Rust.
- Simulation code is **deterministic**: the same save, seed and commands give the same result on every platform.
- **Tunable numbers live in `data/`**, not in code.
- Public Rust items have rustdoc and exported TypeScript has TSDoc.

## Contents

- [Set up](#set-up)
- [Everyday commands](#everyday-commands)
- [How it fits together](#how-it-fits-together)
- [The monthly turn](#the-monthly-turn)
- [Repository layout](#repository-layout)
- [Common changes](#common-changes)
- [Tests and checks](#tests-and-checks)
- [Continuous integration](#continuous-integration)
- [Pull requests](#pull-requests)
- [Versions and releases](#versions-and-releases)
- [Further reading](#further-reading)

## Set up

You need:

- Rust stable, 1.88 or newer
- Node.js 22 or newer and pnpm 10
- The [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS

```sh
git clone https://github.com/anthqiu/airline-manager.git
cd airline-manager
pnpm install
pnpm tauri dev
```

The first build compiles SQLite and all Rust dependencies, so it takes a while. The base data and the map are in the
repository; nothing else is downloaded at run time.

The UI needs the desktop shell. Opening the Vite dev server in a normal browser only shows a message that says so.

## Everyday commands

Run these from the repository root.

| Command | What it does |
| --- | --- |
| `pnpm tauri dev` | Runs the app with hot reload |
| `pnpm tauri build` | Builds the installers for this OS |
| `cargo test --workspace` | Runs the Rust tests |
| `cargo clippy --workspace --all-targets -- -D warnings` | Lints the Rust code |
| `cargo fmt --all` | Formats the Rust code |
| `pnpm --dir ui exec tsc -b` | Type-checks the UI |
| `pnpm --dir ui lint` | Lints the UI |
| `pnpm --dir ui format` | Formats the UI |
| `pnpm --dir ui test` | Runs the UI tests |
| `pnpm bindings` | Regenerates `ui/src/bindings` from the Rust types |
| `cargo run --release -p sim-cli -- run --check` | Plays the US hub scenario for 60 months without a window and checks the results |
| `cargo run --release -p sim-cli -- economics` | Prints each aircraft type's monthly margin, for balance work |
| `cargo doc --workspace --no-deps --open` | Builds and opens the Rust API documentation |

`sim-cli run` also takes `--scenario`, `--turns`, `--seed`, `--ai <number of AI airlines>` and
`--vps <skill>`, and writes metrics with `--csv` and `--routes-csv`.

## How it fits together

| Part | Built with |
| --- | --- |
| Simulation core | Rust, no IO |
| Desktop shell | [Tauri 2](https://v2.tauri.app/) |
| User interface | TypeScript, React, Vite, TanStack Query and Table, Zustand, i18next |
| Map and charts | MapLibre GL JS with an offline PMTiles basemap, ECharts |
| Save files | SQLite with zstd-compressed snapshots |
| Game data | CSV and TOML, compiled into the program |

```
ui (React)  --- commands and queries --->  src-tauri  --->  sim-core  <---  sim-ai
                                               |
                                               +--------->  sim-save  --->  .airsave files

sim-cli  --->  sim-core and sim-ai, without a window
```

- **`sim-core`** holds the world, every rule and the monthly turn. It never touches files, the network or the clock.
  Callers pass the data files in as text.
- **`sim-ai`** decides for the AI airlines and for the player's VPs. It gives the same commands a player would, and the
  core validates them the same way.
- **`sim-save`** reads and writes save files.
- **`src-tauri`** connects the UI to the core, runs the turn on a worker thread, and owns the save folder and the window.
- **`ui`** shows what the core reports and sends the player's input. Types come from Rust through
  [ts-rs](https://github.com/Aleph-Alpha/ts-rs); do not edit `ui/src/bindings` by hand.

Everything a player does is a `Command`. While a month is being planned, a `Session` keeps the queue of commands
with undo and redo. The screens read a preview: the world with the queue already applied. Ending the month hands the
queue to the turn.

## The monthly turn

`advance_month_with_ai` in [`crates/sim-core/src/turn.rs`](crates/sim-core/src/turn.rs) runs ten stages in a fixed order:

1. **Commands:** apply the player's queue.
2. **AI decisions:** AI airlines and the player's VPs give their commands.
3. **Environment:** the business cycle, the fuel price and random events move on.
4. **Fleet changes:** deliveries, C and D checks, lease renewals.
5. **Schedule:** build every aircraft's week and count the month's departures and seats.
6. **Demand:** work out each market from its cities, distance, season and economy.
7. **Share and booking:** split demand between airlines and other ways to travel, then sell seats by cabin and fare.
8. **Operations:** delays, technical failures and cancellations along each aircraft's rotation.
9. **Finance:** revenue, costs, cash, service and brand scores.
10. **Checks and report:** bankruptcy, ageing and the calendar.

Each stage that needs random numbers has its own stream, derived from the seed, the month and the stage. Adding a draw
to one stage therefore does not change the others. The determinism rules are in [AGENTS.md](AGENTS.md#4-architecture-rules).

## Repository layout

```
crates/sim-core/   World state, commands, rules and the monthly turn
crates/sim-ai/     AI airlines and the player's VPs
crates/sim-save/   Save files (.airsave)
crates/sim-cli/    Headless runner for balance and determinism
src-tauri/         Tauri desktop app
ui/                React front end
data/              Base game data (CSV and TOML) and scenarios
tools/data-gen/    Builds airports.csv and cities.csv from public sources
tools/basemap/     Builds the offline world map
tools/icon/        Draws the app icon
docs/              Developer notes, translated READMEs in docs/readme and screenshots in docs/images
```

## Common changes

### Tune a number

Edit `data/rules.toml` or `data/ai_profiles.toml`; every key has a comment with its unit and range. Then run
`cargo test --workspace`, because the balance tests and the snapshot check the results, and `sim-cli run --check`.

`data/airports.csv` and `data/cities.csv` are generated. Change `tools/data-gen/config.toml` and run the
[generator](tools/data-gen/README.md) instead of editing them.

### Add a player action

1. Add a variant to `Command` in `crates/sim-core/src/command.rs`, validate it there and give it typed errors.
2. Add tests for the accepted and the refused cases.
3. Run `pnpm bindings`.
4. Describe the command in `ui/src/features/game/describeCommand.ts` and map new errors to a manual topic in
   `ui/src/services/errorHelp.ts`.
5. Add the texts to every language.

### Add a screen value

Build the value in a `sim-core` view such as `query.rs`, expose it as a Tauri command in `src-tauri/src/commands.rs`
and register it in `src-tauri/src/lib.rs`. Then run `pnpm bindings`, add a wrapper to `ui/src/services/coreApi.ts` and a
hook to `ui/src/hooks/gameQueries.ts`.

### Change text or translate

Texts live in `ui/src/locales/<language>/<namespace>.json`. Every language must have the same keys
and placeholders; `ui/src/locales/locales.test.ts` checks this. Plural keys differ by language: English, Spanish, German
and French have `_one` and `_other`, while Chinese, Japanese and Korean only have `_other`.

A new language also needs an entry in `LANGUAGES` in `ui/src/i18n.ts`, a font in `ui/src/styles.css` if it uses another
script, and a README in `docs/readme`. When you change `README.md`, update the translated READMEs too.

### Add or change a game system

Update the in-game help too:

- a topic in `manual.json` for each language and in `ui/src/features/manual/manualTopics.ts`
- a step in `ui/src/features/tour/tourSteps.ts` if the system is a major one
- a `?` button (`HelpButton`) where players may get stuck

Never type a rule's number into the manual. Add it to `ManualFacts` in `crates/sim-core/src/manual.rs` and use the
placeholder, so the text stays right when the rule is tuned.

### Change what a save stores

Give new fields a serde default where one makes sense. If old saves can no longer be read correctly, raise
`FORMAT_VERSION` in `crates/sim-save/src/lib.rs` and update [docs/data-format.md](docs/data-format.md#save-files-airsave).

### Update the README screenshots

The pictures in `docs/images` show the English interface at 1440 × 900 points and double resolution. Take new ones when a screen
changes noticeably, with a game of your own that holds no personal data.

## Tests and checks

| Kind | Where |
| --- | --- |
| Unit tests | `#[cfg(test)] mod tests` in the Rust file, or `*.test.ts(x)` next to the UI file |
| Scenario and system tests | `crates/<crate>/tests/*.rs` |
| Property tests ([proptest](https://docs.rs/proptest)) | `booking.rs` and `tests/m1_turns.rs` in `sim-core` |
| Snapshot ([insta](https://insta.rs/)) | `crates/sim-core/tests/snapshots/` |
| Balance targets | `crates/sim-core/tests/balance.rs` |
| Cross-platform determinism | The Determinism workflow, or *Diagnostics* on the game's start screen |

There are no end-to-end UI tests yet, so try UI changes in the running app.

If a change is meant to alter results, the snapshot changes with it. Review it with `cargo insta review`
(`cargo install cargo-insta`) and explain the change in the pull request.

## Continuous integration

Three workflows run on every pull request and on `main`:

- **CI** runs formatting, lints, type checks and tests, and fails if the generated bindings are out of date.
- **Determinism** plays 60 months on Windows, macOS and Linux, each on x64 and arm64, and compares every month's state
  hash.
- **Package** builds unsigned installers for Windows (x64, arm64), macOS (universal) and Linux (x64, arm64). They are
  attached to the workflow run for 30 days.

## Pull requests

1. Branch from `main` and keep each pull request to one logical change.
2. Run the checks above on your computer first.
3. Write commit messages as [Conventional Commits](https://www.conventionalcommits.org/), for example
   `fix(ui): keep route table sort on refresh`.
4. Say what changed, why, and how you tested it. Add a screenshot for visible UI changes.
5. If the change departs from a [design document](AGENTS.md#2-design-documents), say so in the description.

Bug reports are welcome as [issues](https://github.com/anthqiu/airline-manager/issues). Please include the version from
*Diagnostics* on the start screen, your OS, and a save file if you can share it.

## Versions and releases

`main` keeps the placeholder version `0.0.0` in `Cargo.toml` and `ui/package.json`. Builds from it show
`git-<short commit hash>` as their version, and the Package workflow names their installers the same way.

A release branch, `release/x.y`, sets the real version in both files and in `Cargo.lock`. The Package workflow is
started by hand on that branch, and its installers go into a GitHub Release tagged `vx.y.z`. Version changes stay on the
release branch; other fixes made there are brought back to `main`.

## Further reading

- [AGENTS.md](AGENTS.md): rules and conventions, and links to the design documents (in Chinese)
- [docs/data-format.md](docs/data-format.md): data files, scenarios and save files
- [docs/native-shell.md](docs/native-shell.md): the desktop window on each platform
- [tools/data-gen/README.md](tools/data-gen/README.md): how airports and cities are generated
- [tools/basemap/README.md](tools/basemap/README.md): how the map is built

## License

The project is licensed under [GPL-3.0-or-later](LICENSE), and contributions are accepted under the same license. Only add
dependencies and data with compatible licenses, and record new data sources in the README.
