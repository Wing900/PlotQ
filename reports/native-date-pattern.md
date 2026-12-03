# Datetime pattern preprocessing

The shared calendar formatter now has a pure code-point preprocessing stage for datetime-specific `%f`, `%z`, `%:z` and `%Z`. It reuses the existing offset formatter. The original pattern is validated in full before scanning, including surrogate text beyond its first NUL. Timezone name validation is lazy, after percent escaping; inserted NUL truncates the final pattern after the original scan finishes. The returned Unicode error span identifies the original pattern or escaped timezone name.

An independent CPython 3.12.1 wrapper capture supplies 14,399 cases, covering short years, fractional and extreme valid offsets, non-ASCII/supplementary text, surrogate runs, escaped modifiers, NUL and repeated directives. Every case passes. CPU no-default strict Clippy passes. The initial generated expected-Vec corpus exceeded the LLVM optimizer stack; static reference slices remove runtime initialization while retaining every expected result.

This stage introduces no Python callback, locale read, cache or Figure owner. Integration into an immutable locale resource and ordinal date queries follows separately; public DateFormatter activation remains pending. Fixed source commit, byte hashes and oracle method are in the adjacent JSON.
