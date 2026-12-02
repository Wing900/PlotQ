# Local ordinal rounding and wall timezone queries

The shared date layer separates the raw UTC ordinal duration from calendar
rounding. `zoned_parts` converts UTC through the immutable timezone resource,
rounds distant dates on the local wall-time axis, resets fold on a second carry,
then resolves the resulting local timezone offset. Fractional fixed offsets are
preserved. `utc_parts` delegates to the same duration decoder and retains its
existing UTC contract. DateParts field validation and encoding are shared by
the formatting and local-time query components.

`ZoneTable::local_offset` uses native history boundaries and recurring rules.
The first wall-transition boundary accepts the original TZif time-type-zero
offset; that declaration can differ from the UTC pre-history offset. Subsequent
boundaries use neighboring offsets and the supplied fold. Annual rules retain
the dateutil 4.0.0 local gap/fold policy, nearby-year behavior and final-history
guard. No host datetime query or second timezone cache is involved.

The independent corpus contains 41,578 wall queries and 32,301 Matplotlib
num2date products. All match civil fields, fold, offset and timezone name. It
includes ten real timezone histories, five synthetic TZif resources and two
fractional fixed zones, three epochs, explicit/future transitions, both fold
values, microseconds around second carry and randomized years. One synthetic
resource deliberately gives time-type zero, UTC pre-history and the first
transition different offsets. The fixture/report retain source and data hashes.
The existing UTC, timezone and 42,400 Windows formatting comparisons also pass.
Strict core Clippy passes.

Reproduce with baseline Python `tools/date_zoned_oracle.py`, then
`cargo test -p matplotlib-gx-core --lib solve::date --locked --offline`.

Public date formatter/locator integration, locale resource extraction, custom
timezone callback protocols and Python-facing error text remain subsequent
work. This component does not close the date or C7 support matrix.
