# Logit integer diagnostic checkpoints

The shared Logit selection adapter now keeps the original source iterator and returns at each scalar diagnostic checkpoint. Python publishes pending events before native iteration resumes. Integer absolute, complement and doubled-value operations retain source-width overflow behavior; original scalar objects remain available to final owner publication.

The independent official fixture contains 1,233 integer and mixed-input cases, including callbacks that mutate the next iterator element. These and the existing 1,965 floating cases pass on the unmodified integration wheel; strict CPU Clippy passes. Exact fixture and binary hashes are in native-logit-integer-selection.json.

Reproduce with tools/logit_integer_selection_oracle.py --fixture tests/fixtures/logit-integer-selection.json --site <wheel-site> --report <output.json>, and the corresponding logit_selection_oracle.py floating fixture.

This commit changes the private selection adapter. Static gx.14 source activation remains a candidate pending object-array, multidimensional and resized-input compatibility review. Other Formatter/Locator entries and the older Logit batch kernel remain ongoing; C4/C7 are incomplete.
