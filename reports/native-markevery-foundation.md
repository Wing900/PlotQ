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
ties, coincident vertices and nonfinite filtering. The core module is a C5
component; `frontend/artists/linemarker.py` still uses the old sampler until C7
integration. These checks do not establish frontend deletion or performance.
