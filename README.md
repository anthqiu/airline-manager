# Airline Manager

An open-source, single-player, turn-based airline management simulation for desktop.

> **Status:** alpha (0.4). The desktop app is playable, with AI rival airlines, an economy with
> seasons and random events, and VPs that can run parts of the airline for you. Start a sandbox airline at any airport or
> take over a large three-hub US network. A quick tour introduces every system, and the in-game manual (the `?` buttons)
> explains the details. Expect rough edges and balance changes; saves may stop loading between alpha versions.
> Saves are stored in the app data folder.

## About the game

- **Turn-based:** one turn is one month. Plan, then press *End month* to let the simulation run the month.
- **Sandbox:** inspired by Cities: Skylines and NIMBY Rails. The in-game calendar starts at Year 1 and the economy is
  simulated internally, with no tie to real-world dates, prices or news. Play is endless by default; challenge scenarios are planned.
- **What you manage:**
  - Airports and slots (slot seasons with use-it-or-lose-it rules), bases and hubs
  - Fleet: buy, lease, refit, store, retire; C/D checks
  - Route planning and network design
  - Weekly aircraft scheduling, connecting passengers at hubs and flight waves (banks)
  - Service: items (catering, bags, seats, entertainment, Wi-Fi, ground) combined into editable presets
  - Fares and revenue management (fare ladders, discount seats, overbooking)
  - Airport property (lounges, hotels, parking and retail) and stadium naming rights
- **Economy:** world and regional business cycles, seasons that differ by city, and optional random events.
- **World:** a global map with real geography. Airlines are fictional; aircraft types are real passenger aircraft with approximate figures. Manufacturer and model names are trademarks of their owners and are used only to identify the aircraft.
- **Competition:** AI airlines with different strategies (low-cost, full-service, regional).
- **Automation:** hire VPs to run pricing, the network, the fleet, finance or airport business, so you can focus on what you enjoy.
- **Modding (planned):** data-only mods (CSV/TOML) for cities, airports, aircraft types, rules and scenarios.

## Platforms

| OS | Architectures | Channels |
| --- | --- | --- |
| Windows 10/11 | x64, arm64 | Steam |
| macOS 12+ | Apple Silicon, Intel | Steam, Mac App Store |
| Linux | x64, arm64 | Steam |

The source code is free. Store builds are a way to support development.

## Tech stack

- **Simulation core:** Rust (deterministic, headless, testable via a CLI)
- **Desktop shell:** Tauri 2, with a native window per platform (see [docs/native-shell.md](docs/native-shell.md))
- **UI:** TypeScript, React, Vite, MapLibre GL JS, ECharts, TanStack Table
- **Saves:** SQLite + zstd snapshots
- **Game data:** CSV and TOML

All game logic lives in Rust; the UI only displays state and sends commands.

## Design documents

The design documents are currently written in Chinese.

- [Gameplay design](https://claude.ai/artifact/WHN2ooJPvTaugvpUougZKp): airline operations facts and game rules
- [Program design](https://claude.ai/artifact/DcRb6Epa1Qw7DM3bEvACvC): architecture, data model, turn pipeline, testing and release plan

## Repository layout

```
crates/sim-core   Simulation: world state, commands, monthly turn pipeline
crates/sim-ai     AI airlines and the player's VPs
crates/sim-save   Save files (.airsave: SQLite + zstd)
crates/sim-cli    Headless runner for balance and determinism tests
src-tauri/        Tauri desktop app (commands and queries for the UI)
ui/               React front end (MapLibre map)
data/             Base game data (CSV + TOML)
tools/            Data and map build scripts
docs/             Developer documentation
```

## Building

You need:

- Rust (stable)
- Node.js 22 LTS and pnpm 10
- The [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS

```sh
pnpm install
pnpm tauri dev                       # run the app with hot reload
pnpm tauri build                     # build installers for this OS
cargo test --workspace               # Rust tests
cargo run -p sim-cli -- run --check  # play the US hub scenario for 60 turns and check the results
pnpm --dir ui test                   # UI tests
pnpm bindings                        # regenerate ui/src/bindings from Rust types
```

CI builds unsigned installers for Windows (x64, arm64), macOS (universal) and
Linux (x64, arm64) in the **Package** workflow, and compares determinism
hashes across all six OS/CPU combinations in the **Determinism** workflow.

### Versions

`main` keeps the placeholder version `0.0.0` in `Cargo.toml` and
`ui/package.json`. Builds from it show `git-<short commit hash>` as their
version, and the Package workflow names their installers the same way.
A release branch (`release/x.y`) sets the real version in both files, and its
builds show that version.

## Data sources

| Data | Source | License |
| --- | --- | --- |
| Coastlines, lakes, country borders | [Natural Earth](https://www.naturalearthdata.com/) | Public domain |
| Airports | [OurAirports](https://ourairports.com/data/) | Public domain |
| Cities (names, positions, metropolitan population) | [Natural Earth](https://www.naturalearthdata.com/) populated places | Public domain |
| Population of about 30 towns missing there | [Wikidata](https://www.wikidata.org/) | CC0 |
| Income and tourism indices (GDP per capita PPP, international arrivals) | [World Bank](https://data.worldbank.org/) World Development Indicators | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |

## Contributing

Read [AGENTS.md](AGENTS.md) first. It defines the architecture rules, naming and comment conventions, and testing
requirements for both human contributors and AI coding agents. In short:

- All code, comments, commits and docs in the repository are written in **English**.
- No game logic in the front end.
- Simulation code must stay deterministic across platforms.
- Public APIs are documented with rustdoc (Rust) and TSDoc (TypeScript).

## Data sources

- Coastlines and borders: [Natural Earth](https://www.naturalearthdata.com/) (public domain)
- Airports: [OurAirports](https://ourairports.com/data/) (public domain)
- Cities: [Natural Earth](https://www.naturalearthdata.com/) populated places (public domain), a few missing towns from [Wikidata](https://www.wikidata.org/) (CC0)
- Income and tourism indices: derived from [World Bank](https://data.worldbank.org/) World Development Indicators (CC BY 4.0)

## License

[GPL-3.0](LICENSE)
