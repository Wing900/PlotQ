# Official axes oracle

Status: entry point and package written, not executed. Running it needs
explicit user authorization and the independent `.venv-baseline` Matplotlib
3.11.2 environment.

`official_axes_oracle.py` is a 27-line entry point. The implementation lives in
the sibling package:

| File | Role |
|---|---|
| `official_axes_oracle.py` | Entry point: inserts its own directory on `sys.path`, calls `c05_oracle.cli.main` |
| `c05_oracle/input.py` | Input schema, frozen-block checks, override replay, reject matching |
| `c05_oracle/identity.py` | Matplotlib version, source tree, installed modules, font and oracle-source hashes |
| `c05_oracle/extract.py` | The only module that imports Matplotlib; reads official spine, tick, label and formatter objects |
| `c05_oracle/cli.py` | Argument parsing, environment setup, scene loop, output writing |

The split moved code between files; it did not change extraction behavior. The
oracle imports only Matplotlib and the standard library. No PlotQ product module
and no A module is imported, so it cannot manufacture "expected" values from
the implementation under test.

## Command

From the PlotQ repository root:

```powershell
.venv-baseline\Scripts\python.exe experiments\2026-11-12-c05-linear-axes\oracle\official_axes_oracle.py `
  --scenes experiments\2026-11-12-c05-linear-axes\scenes.json `
  --output output\2026-11-12\c05-oracle\oracle.json `
  --source-commit d3ca9172e392048ec242b90e8423e88d1a3000b2 `
  --source-tree ..\matplotlib
```

The script sets `MPLCONFIGDIR` under the output directory, forces Agg, verifies
the installed version is 3.11.2, verifies the source-tree `HEAD` equals
`--source-commit`, hashes the four reference source files, the four installed
source files, the resolved font file and all six oracle source files. A dirty
tracked source tree fails unless `--allow-dirty-source` is passed and the dirty
flag is recorded.

`--draw` calls `fig.canvas.draw()` before reading transforms. The default path
reads transforms directly and records `canvas_draw=false`; that keeps this
slice independent of glyph rasterization. `--overwrite` is required to replace
an existing output. `--only` is for ad-hoc diagnostics; a full reference run
omits it and writes every scene.

## Split-oracle identity

`identity.oracle_sources_sha256` maps each of the six files above to its own
SHA-256, and `identity.oracle_source_sha256` is a combined digest over that
manifest. The comparator requires exactly those six names with 64-hex values,
so a partially edited oracle cannot pass the identity gate. Editing a module
without regenerating the oracle invalidates the reference.

## What is read

- `ax.bbox` and `fig.bbox` for the requested/actual Axes rectangle and canvas.
- `spine.get_transform()` applied to the adjusted spine path for four spine
  endpoints.
- `axis._update_ticks()` for the official drawn/not-drawn split.
- `tick.tick1line.get_transform()` and the marker path scaled by
  `markersize * dpi / 72` for tick segments.
- `tick.label1.get_transform()` applied to the label position for label
  anchors; `ha`/`va` come from the label artist.
- `ScalarFormatter.get_offset()`, `formatter.offset` and
  `formatter._orderOfMagnitude`.

`axis._update_ticks()` and `spine._adjust_location()` are private Matplotlib
calls. They are deliberate oracle hooks: the harness reads the official objects
instead of reimplementing the filtering and spine bounds. The source file
hashes record exactly which implementation produced the reference.

## What is not covered

Anchors and endpoints are geometry only. No glyph outline, text bbox, font
hinting, raster, layout or offset-text placement is produced. Full text
rendering belongs to C06. The oracle also does not exercise minor ticks, log
scales, 3D, time axes or DPR scaling.

## Provenance

- Reference source: `../matplotlib/`, tag `v3.11.2`, commit
  `d3ca9172e392048ec242b90e8423e88d1a3000b2`.
- Installed wheel: independent `.venv-baseline/`, Matplotlib 3.11.2, Agg.
- The wheel is not a local build of that checkout; both identities are
  recorded separately in `identity.reference` and
  `identity.source_reference`.
