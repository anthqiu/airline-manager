# Airport extractor

Builds `data/airports.csv` from [OurAirports](https://ourairports.com/data/)
(public domain). The committed file was built from
`airports.csv` at commit `f197478cd89b8b81005f61ebaf4dd42b5d9a8a49` of
github.com/davidmegginson/ourairports-data.

```sh
curl -sSfL -o /tmp/airports.csv \
  https://raw.githubusercontent.com/davidmegginson/ourairports-data/f197478cd89b8b81005f61ebaf4dd42b5d9a8a49/airports.csv
python tools/airports/extract_airports.py --src /tmp/airports.csv --out data/airports.csv
```

See `docs/data-format.md` for the columns.
