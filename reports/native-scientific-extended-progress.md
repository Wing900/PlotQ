# Extended builtin formatter math products

2026-12-03. Implementation in progress; no complete extended MathText acceptance is claimed.

The independent Matplotlib 3.11.2 oracle currently contains 804 vectors from 67 distinct formatter/composition strings, six math font families, and two point-size/DPI pairs. It records 10 actual font-file identities, glyph IDs, origins, sizes and rule rectangles. `scientific_extended_oracle.py` resets rc defaults and captures Logit labels, overlines, fractions, multiplication, Engineering labels with external units, and Engineering offsets with mixed math/plain segments. Fixture hashes are in `tests/fixtures/scientific-extended-oracle/manifest.json`.

The resource and geometry layers are separate:

- `ShapeSource` distinguishes plain text from an explicit manifest-face/glyph resource. The existing ShapeCache retains one capacity, queue and statistics domain; its font revision retains resource invalidation authority. Exact glyph products use the same TextService and raster cache. CPU strict clippy and the cross-domain cache/eviction/resource regression passed.
- `scientific/boxes.rs` is an ephemeral box kernel. Fraction geometry matches the 12 official family/size/DPI cases, including glyph origins and rule rectangles, within 2e-12. This kernel does not own fonts or a cache.
- `scientific/syntax.rs` is an iterative arena parser. It supports numeric rows, explicit fonts, scripts, fraction and overline nodes. A 10,000-group nesting test confirms parsing does not use recursive call-stack depth; syntax rejection and structure checks passed.
- `scientific/composition.rs` is a resource-agnostic arena evaluator. Numeric and mixed-font products are integrated; all 804 frozen vectors pass the actual wheel.

Integration must carry exact per-glyph face and glyph ID into the resident renderer. CM and STIX numbers and symbols cannot be remapped through the primary Unicode shaper. Numeric rule rectangles now use the existing decoration stroke path with the same text rotation and clip; their rectangular coverage is verified below. The frontend passes declarative font-role identities from its FontManager boundary; all metrics, box composition, glyph origins and rule geometry remain native. No Python MathText fallback or second font/layout cache is used.

Remaining: broader custom-unit grammar and nondefault math roles need independent acceptance. Arbitrary user TeX is not implied by the restricted parser additions.

Numeric mathdefault increment: 192 official vector cases now pass native core and real-wheel checks, including fractions, overlines and dot multiplication across all six families. Existing scientific/family/fallback regressions also pass. The bridge carries exact face/glyph identity, rule rectangles, and the TextAuthority font generation. Stale-generation draw refusal preserves the last framebuffer.

Rule geometry uses existing native decoration strokes with butt caps. An actual render/window wheel compared these against existing FillSession rectangles for 168 combinations of angle, subpixel thickness, alpha, rectangular clip and painter order: every channel matched exactly. No new fill authority or FigureRect ABI was introduced. The same wheel passed prior scientific and line-layout tests, and eight prior scientific-angle frames retained identical hashes after switching to explicit glyph resources. Reports: `native-scientific-rules.json` and `native-scientific-explicit-rotation.json`.

Eng mixed math/plain units and offsets now pass all 804 vectors / 4332 glyphs, including exact CM/STIX face identity. The existing TextService owns font loading, kerning and glyph resources. Forty-eight actual mixed-font draw cases cover six families and eight angles; repeated frames match exactly while Python MathText and the compatibility glyph loop are blocked. The new wheel also passes the prior 192 numeric vectors, all 168 rule coverage cases and stale-resource rollback. Reports: `native-scientific-mixed.json`, `native-scientific-mixed-rules.json`.

Reproduction (baseline Python, unmodified extracted wheel): `python tools/scientific_mixed_check.py --site <wheel-site> --report reports/native-scientific-mixed.json`; `python tools/scientific_rules_check.py --site <wheel-site> --report reports/native-scientific-mixed-rules.json`. Wheel native SHA-256: `0395e11052d6d5125ae43dc03a5b2c3bff12db48948d88241f8eed8aaf7dae2c`. Subsequent source changes only collapse three nested conditions and update typing/attribution; CPU strict clippy passes on that final source. Core scientific tests: 10 passed.

Boundary: the mixed path accepts mathtext.default normal/rm/it/bf/default/regular; other roles remain pending. The preexisting numeric path runs first, retaining its accepted declarations. The frozen matrix uses rc defaults; custom font files, absent glyph combinations and arbitrary unit syntax beyond the matrix are not claimed fully verified. Full C4/C7 completion and static ticker integration remain separate work.
