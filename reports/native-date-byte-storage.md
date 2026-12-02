# Raw calendar locale storage

DateLocale and DateZone now accept either UTF-8 strings or opaque byte resources. The existing UTF-8 formatting API forwards to one shared ASCII-directive engine; numeric/calendar logic is unchanged. format_windows_bytes returns raw composed bytes, allowing a future locale adapter to decode the complete output once. There is no independent alternate formatter or sentinel substitution.

This matters on the pinned Windows CPython 3.12.1 host. LC_TIME can produce UTF-8 bytes while LC_CTYPE uses Chinese CP936. Decoding individual names and concatenating them changes malformed-sequence recovery. Windows ACP also maps the single-byte euro differently from the Python cp936 codec. The independent capture round-trips through Windows mbcs and retains source bytes.

Validation: 12,096 independent datetime.strftime results across six LC_TIME resources, twelve months, seven consecutive days, AM/PM, year 1/1899/2024/9999, names, modifier forms, embedded NUL and mixed name/numeric output. These pass alongside the prior 42,400 C-locale cases and invalid-resource contracts. Core strict Clippy passes with and without text. Fixture hashes and the frozen encoding/locale identity are in native-date-bytes-oracle.json. Reproduce capture using tools/date_bytes_oracle.py on the recorded Windows host; run cargo test -p matplotlib-gx-core --lib --no-default-features solve::date::format::tests --locked --offline.

Reference mechanism: CPython v3.12.1 Modules/timemodule.c disables wcsftime on Windows and performs locale encoding before strftime and whole-output locale decoding afterward: https://github.com/python/cpython/blob/v3.12.1/Modules/timemodule.c#L703-L877 . The oracle records the installed interpreter behavior independently of the new engine.

This commit supplies native byte storage and composition. General locale expansion-pattern ingestion, final locale codec/error handling in NativeDateInputs, public DateFormatter activation and date recurrence remain open. The existing provider still uses its established UTF-8/C-locale input contract.
