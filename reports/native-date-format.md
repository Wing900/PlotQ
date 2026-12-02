# Native datetime formatting component

`solve/date/format.rs` formats civil fields using explicit immutable locale and
timezone declarations. It does not read Rust process locale, invoke a Python
formatter, or own a layout cache. Calendar names, locale expansion patterns and
the CRT process-timezone strings are input resources. Aware offsets retain
microseconds and timezone names remain literal, including percent characters.

The Windows parser implements numeric calendar/clock fields, ordinal and ISO
weeks, locale and compound directives, E/O and # modifiers, `%f`, `%z`, `%:z`
and `%Z`. It preserves CPython's early-year `%y` validation order, embedded-NUL
termination and timezone-name insertion boundaries. Invalid civil fields and
cyclic locale patterns return typed errors. The core keeps `unsafe_code=forbid`.

The independent capture uses unchanged Python 3.12.1 `datetime.strftime` with
Windows CRT and the C locale. All 42,400 outputs/errors match exactly: years
1 through 9999, year/week edges, random dates, naive/aware values, positive and
negative fractional offsets, Unicode and percent/NUL-containing timezone names,
valid modifiers and invalid directives. Two core test groups cover the corpus
and invalid declarations. The JSON report records the fixture hash. The source
fixture is byte-preserved by `.gitattributes`.

Reproduce with baseline Python `tools/date_format_oracle.py`, then
`cargo test -p matplotlib-gx-core --lib solve::date::format --locked --offline`.
The committed fixture needs no Python runtime during Rust tests.

This component does not complete DateFormatter migration. Locale resource
extraction and non-C locale comparison, ordinal-to-local rounding and DST carry,
public DateFormatter/AutoDateFormatter/ConciseDateFormatter wiring, date tick
recurrence and failure-state publication remain open. The existing UTC calendar
and immutable timezone components are reused by the subsequent integration.
