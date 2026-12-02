# Owned Python Unicode storage transport

A small matplotlib-gx-python-text crate copies CPython string storage to owned Unicode code points and creates builtin strings from checked owned input. It retains lone surrogates, supplementary characters and embedded NUL. It performs no encoding lookup, subclass text hook, calendar computation or formatting. This separates Python storage from platform locale transport and native presentation.

The sole unsafe module reads PyO3's UCS1/UCS2/UCS4 representation while its immutable Bound owner remains attached, then immediately copies it without Python calls or interpreter release. Construction validates the code-point range and Py_ssize_t length before calling the full CPython Unicode API; CPython copies the supplied slice and retains no pointer. Core and the Python product bridge retain their unsafe-forbid policies.

Three independent interpreter-backed groups pass: ord/chr comparison across storage widths and the complete surrogate range; subclass guards that raise on encoding, iteration, length and string conversion; and owned copies/concurrent reads after caller-reference release. Invalid code points are rejected before construction. Strict all-target Clippy passes.

Validation uses the pinned PyO3 0.30.1 full CPython API and baseline CPython 3.12.1. Commands: PYO3_PYTHON=<baseline-python> cargo test -p matplotlib-gx-python-text --locked --offline; cargo clippy -p matplotlib-gx-python-text --all-targets --locked --offline -- -D warnings. A dedicated C-drive target keeps these interpreter tests independent of product builds.

This supplies lossless transport for date locale resources and later native text consumers. Date resource ownership/public source activation remains the next integration step.
