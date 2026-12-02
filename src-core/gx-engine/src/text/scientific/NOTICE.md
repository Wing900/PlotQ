# Scientific numeric layout attribution

The restricted box solver follows Matplotlib 3.11.2 `_mathtext.py`, including
`TruetypeFonts`, `DejaVuSansFontConstants`, `Char`, `Hlist`, `Parser.symbol`,
`Parser.subsuper` and `Output.to_vector`. The pinned source SHA-256 is
`ff66e42b5c2130a8e3f04249d8191c24f433c42892f8a0c5d66d5526748d6132`.

Copyright (c) 2012- Matplotlib Development Team; All Rights Reserved.
Copyright (c) 2002-2011 John D. Hunter; All Rights Reserved.

The full license is retained in
[LICENSE-matplotlib.txt](../../solve/axis/LICENSE-matplotlib.txt).

Changes: a restricted iterative grammar covers scientific notation, fractions,
overlines and mixed plain/math spans emitted by standard numeric formatters.
The box solver consumes explicit metric and font-role declarations. Pinned
`_mathtext_data.py` tables supply Computer Modern and STIX Sans character
selection; their source hash is recorded in generated `font_tables.rs`.
Font bytes and exact glyph resources come from the existing verified
TextService; `ttf-parser` supplies metrics and kerning quantized to FreeType's
numeric policy. Declared native fallback follows the selected font family.
There is no runtime Python MathText parser or separate font cache. Invalid
syntax, unsupported faces, numeric limits and allocation failures are typed
errors. Independent official vector output is frozen as Rust fixtures.
