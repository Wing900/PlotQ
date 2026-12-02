# Native Line2D marker selection

`geometry::markevery` accepts all finite vertices, signed slices, repeated or
negative explicit indices, boolean masks, and display-distance spacing. It
returns original source indices without Python Paths, copied point arrays or
per-marker callbacks. Nonaffine scale transforms belong to the native transform
stage; distance selection consumes those coordinates plus the final affine and
Axes size. Data-only selectors do not depend on viewport revisions.

Distance sampling follows the fixed Matplotlib 3.11.2 `_mark_every_path`
contract: remove nonfinite vertices, accumulate display distances, consider
only theoretical markers adjacent to vertices, select the nearest actual
distance (ties choose the earlier vertex), and deduplicate. It retains O(N)
storage even for arbitrarily small positive spacing, with sorting/search work
O(N log N). There is no N-by-marker-count temporary matrix. Errors are typed;
output order and repeated explicit indices are preserved.

`tools/native_markevery_reference.py` runs only in the isolated pinned baseline.
Its 360 exact-index fixtures cover reversed/sheared affines, multiple Axes
sizes, repeated/nonfinite source vertices, negative/positive starts and spacing
down to 1e-12. `native-markevery-reference.json` records the source and fixture
SHA-256. Four Rust tests passed with:

```text
cargo test --locked -p matplotlib-gx-core --lib geometry::markevery
```

Additional assertions cover negative slices, mask/index errors, equal-distance
ties, coincident vertices and nonfinite filtering.

The CollectionSession bridge now accepts sampling declarations and returns an
owned compact coordinate array. `frontend/artists/linemarker.py` delegates
selection and finite filtering to it; its official `_mark_every_path` import and
call are deleted. Python preserves slice/index type extraction (including huge
integer slice endpoints), object identity and update dependency keys.

Wheel verification used SHA-256
`c92591c2fe3050c8900cb99778c256c9d355702cb9ea82e931cbab8d97ef9581`, built with
the concurrent C6 camera integration. `tests/python/native_marker_selection.py`
passed four tests: typed selectors/strides/ownership, errors/ties, close, and
first draw plus data/range/style/DPI/steady redraw with the old official sampler
poisoned. The existing `test_2d_c07_product.py` suite passed all 16 tests.

Remaining C3/C5/C7 work includes replacing the nonaffine TransformedPath input,
native source residency to avoid repeated boundary copies on changed selection,
and eliminating Python array-key scans. This partial entry integration does not
establish full frontend deletion or the performance gate.
