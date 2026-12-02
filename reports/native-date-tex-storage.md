# Lossless date TeX wrapping

The date-label wrapper now shares one generic unit kernel between valid Rust strings and Python-compatible Unicode code points. Lone surrogates survive the latter API. ASCII word boundaries, minus/colon braces and escaped spaces retain the original behavior.

An independent 761-case oracle includes all single-byte characters, Unicode/surrogate inputs, embedded NUL, literal TeX fragments and deterministic random text. It caught an observable edge: source non-overlapping removal of empty mathdefault wrappers can span generated and literal text. The shared kernel performs that same final replacement instead of deleting only structurally generated empty groups.

All 761 products pass through the code-point entry, and every valid Unicode input also passes through the existing string entry. The prior 42,400 Windows C-locale and 12,096 raw locale references, plus invalid-resource contracts, pass in the same four test groups. Core strict Clippy passes with and without text. Capture with tools/date_tex_oracle.py and run cargo test -p matplotlib-gx-core --lib --no-default-features solve::date::format::tests --locked --offline. The fixture hash is in native-date-tex-oracle.json.

This closes wrapper text transport for upcoming locale-resource integration; it does not activate public date formatters.
