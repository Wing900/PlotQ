# Official text oracle

Status: draft, statically parsed only. Not executed. The baseline venv at
`.venv-baseline/` is present and reports matplotlib 3.11.2; the earlier
"not materialized" note is superseded.

## Authorized run command

```powershell
.venv-baseline\Scripts\python.exe experiments\2026-11-16-c06-text\oracle\official_text_oracle.py `
  --scenes experiments\2026-11-16-c06-text\scenes.json `
  --output output\2026-11-17\c05-c06-closure-160937\c06-oracle\oracle.json `
  --source-commit d3ca9172e39204ec242b90e8423e88d1a3000b2 `
  --source-tree ..\matplotlib
```

Exit `0` writes the reference; any version, commit, dirty-tree, font or input
failure stops the sequence. The oracle records its own source SHA-256 and the
scenes/manifest SHA-256.

## Per-file hashes

| File | Role |
|---|---|
| `official_text_oracle.py` | Single-file entry point; reads scenes, measures labels via FreeType/Agg, writes oracle.json |

## What the oracle extracts

For each label:

- `advance_px` from the FreeType advance of the shaped run.
- `ink_bounds` from `Text.get_window_extent()` converted to baseline-relative
  PlotQ pixels (bottom-left origin, +Y up).
- `ascent_px` / `descent_px` / `line_height_px` / `baseline_px` from the
  FreeType face metrics at the requested physical size.
- `glyph_count` from the `TextPath` glyph sequence.
- `glyphs` with `glyph_id` / `face_index` / `x` / `y` / `advance_px` from the
  `TextPath` vertices, normalised to PlotQ orientation.

The oracle never loads OS fonts: it resolves the frozen DejaVu Sans from the
matplotlib wheel's `mpl-data/fonts/ttf` directory and records the file
SHA-256. CJK fallback uses SimHei from the fixture directory when the manifest
declares it.

## Not run

- Oracle execution and `fig.canvas.draw()`.
- Font file resolution and SHA-256 verification.
- Any metric or glyph extraction.
