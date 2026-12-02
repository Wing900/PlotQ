# Scientific numeric layout attribution

The restricted box solver follows Matplotlib 3.11.2 `_mathtext.py`, including
`TruetypeFonts`, `DejaVuSansFontConstants`, `Char`, `Hlist`, `Parser.symbol`,
`Parser.subsuper` and `Output.to_vector`. The pinned source SHA-256 is
`ff66e42b5c2130a8e3f04249d8191c24f433c42892f8a0c5d66d5526748d6132`.

Copyright (c) 2012- Matplotlib Development Team; All Rights Reserved.
Copyright (c) 2002-2011 John D. Hunter; All Rights Reserved.

The full license is retained in
[LICENSE-matplotlib.txt](../../solve/axis/LICENSE-matplotlib.txt).

Changes: only the existing frontend numeric grammar is parsed. The tree-based
general math parser becomes a pure numeric box solver with explicit metric
policy. Font bytes come from the existing verified TextService; `ttf-parser`
supplies design metrics, quantized to the unhinted FreeType numerical policy.
Python callbacks, global font configuration and fallback are absent. Invalid
syntax, unsupported faces, numeric limits and allocation failures are typed
errors. Independent official vector output is frozen as Rust fixtures.
