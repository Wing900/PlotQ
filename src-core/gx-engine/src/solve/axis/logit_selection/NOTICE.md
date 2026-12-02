# Partial-order index sorting

`sort.rs` follows the run scheduling and comparison semantics of CPython 3.12.10 `Objects/listobject.c` so that NumPy scalar tuple keys containing NaN retain the original `sorted` result.

Reference: https://github.com/python/cpython/blob/v3.12.10/Objects/listobject.c

Copyright (c) 2001 Python Software Foundation. All rights reserved.
The accompanying `LICENSE-cpython.txt` preserves the upstream license and copyright history.

Modifications: safe Rust index slices replace Python objects and reference management; bound-seeking is unified around a monotonic predicate; temporary vectors replace raw-pointer scratch storage. Numeric key construction and diagnostic publication remain separate. No Python interpreter or object comparator is called by this implementation.
