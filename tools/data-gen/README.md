# Base data generator

Builds `data/airports.csv` and `data/cities.csv` from public data sources.
The game embeds the generated files; it never reads the sources or goes
online. Tune the generated indices in `config.toml` and regenerate; do not
edit the CSV files by hand.

## Sources

| File | Source | License |
| --- | --- | --- |
| `airports.csv` | [OurAirports](https://ourairports.com/data/), `https://davidmegginson.github.io/ourairports-data/airports.csv` | Public domain |
| `runways.csv` | [OurAirports](https://ourairports.com/data/), `https://davidmegginson.github.io/ourairports-data/runways.csv` | Public domain |
| `ne/ne_10m_populated_places.dbf` | [Natural Earth](https://www.naturalearthdata.com/) 1:10m populated places 5.1.2, `https://naciscdn.org/naturalearth/10m/cultural/ne_10m_populated_places.zip` | Public domain |
| `wb_gdp/API_NY.GDP.PCAP.PP.KD_*.csv`, `wb_gdp/Metadata_Country_*.csv` | World Bank WDI, GDP per capita, PPP (constant international $), `https://api.worldbank.org/v2/en/indicator/NY.GDP.PCAP.PP.KD?downloadformat=csv` | CC BY 4.0 |
| `wb_arr/API_ST.INT.ARVL_*.csv` | World Bank WDI, international tourism, number of arrivals, `https://api.worldbank.org/v2/en/indicator/ST.INT.ARVL?downloadformat=csv` | CC BY 4.0 |

The committed data was generated from downloads made on 2026-12-20.

## Usage

```sh
mkdir -p /tmp/data-src && cd /tmp/data-src
curl -sSfL -o airports.csv https://davidmegginson.github.io/ourairports-data/airports.csv
curl -sSfL -o runways.csv https://davidmegginson.github.io/ourairports-data/runways.csv
curl -sSfL -o ne.zip https://naciscdn.org/naturalearth/10m/cultural/ne_10m_populated_places.zip
curl -sSfL -o gdp.zip "https://api.worldbank.org/v2/en/indicator/NY.GDP.PCAP.PP.KD?downloadformat=csv"
curl -sSfL -o arr.zip "https://api.worldbank.org/v2/en/indicator/ST.INT.ARVL?downloadformat=csv"
unzip -o ne.zip -d ne && unzip -o gdp.zip -d wb_gdp && unzip -o arr.zip -d wb_arr
cd -   # back to the repository root
cargo run --release -p data-gen -- --sources /tmp/data-src
```

Options: `--config <file>` (default `tools/data-gen/config.toml`) and
`--out <dir>` (default `data`).

## How cities are built

1. Natural Earth places below `min_population` are ignored, and a place
   within `merge_radius_km` of a larger one **of the same country** is treated
   as part of it. Hong Kong and Shenzhen, or El Paso and Ciudad Juárez, stay
   two cities.
2. Each airport serves one place of its own country within
   `airport_radius_km`:
   1. the one `[[extra_places]]` or `[airport_cities]` in `config.toml` gives it;
   2. else its own town, if the OurAirports municipality is a place from step 1
      (or the city that place is part of);
   3. else the place that maximises
      `POP_MAX / max(distance, airport_distance_floor_km)^2`;
   4. else, if only foreign cities are in reach, its own small town below
      `min_population`.

   Places that no airport serves are dropped. `[airport_cities]` also holds
   the exceptions to the country rule (Basel, Andorra).
3. The main airport of a city is its closest `large_airport`, or its closest
   airport if it has none. Its IATA code becomes the city code unless
   `[metro_codes]` gives the IATA metropolitan code.
4. Income, business and tourism indices and the season curve follow the
   formulas in `config.toml`. Income and tourism are country-level figures,
   so cities in one country differ only by size, capital or world-city status,
   and whether a small town has a large airport.

After regenerating, saves still load: they store the city codes and
`sim_core::relink` translates their city IDs. If a code now means another
city, though, saves written before the change need a mapping in `sim-save`.

See `docs/data-format.md` for the output columns.
