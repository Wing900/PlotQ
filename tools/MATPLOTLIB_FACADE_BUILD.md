# Facade build interface (design, not yet an implemented builder)

The read-only `matplotlib_facade_inventory.py` tool freezes source files and
decorated method bodies from the independent official 3.11.2 environment:

```
python tools/matplotlib_facade_inventory.py --output reports/matplotlib-facade-source-inventory.json
```

The subsequent reproducible builder should implement the following explicit
stages. These command names describe the proposed interface; no builder currently
claims to implement them.

1. `facade verify-source --archive SOURCE --manifest MANIFEST`: verify the pinned
   official source/archive SHA-256, distribution/version/license metadata and
   every input path/hash. Refuse arbitrary versions, missing files, symlinks
   outside the extraction root and unexpected source changes. Never edit an
   installed site-packages directory.
2. `facade assemble --source SOURCE --recipe RECIPE --output STAGING`: create an
   isolated package source tree and apply reviewed static replacements. Recipe
   entries identify path, class/method, old decorated-body SHA, replacement file,
   replacement SHA and removed helper symbols. Replacements preserve signatures,
   descriptors and API docstrings. Write exact before/after source manifests.
3. `facade check --tree STAGING --recipe RECIPE`: parse the assembled Python AST;
   verify each intended delegation and exact old-body/helper deletion. Reject
   runtime setattr/method swapping, import hooks, projection-registry replacement,
   dynamically generated methods, environment switches and old numerical fallback
   bodies. Check packaging contents and imports in addition to source text.
4. `facade wheel --tree STAGING --output WHEELS`: build a versioned product variant
   such as `3.11.2+gx.1`, with the exact provider ABI and upstream license notices.
   Record compiler/build tool versions, wheel hash, source/recipe hashes and native
   provider dependency identity. Reproducibility includes the upstream compiled
   components; any reuse of official binary artifacts must be explicitly hashed
   and licensed in the recipe, not copied from an arbitrary venv.
5. `facade verify-wheel --wheel WHEEL --oracle FIXTURES`: install into a clean
   environment, enforce provider ABI, run source/body deletion inspection and
   dynamic standard-API query/event guards. Include existing Figure attach,
   pre-first-draw queries, callback reentrancy, shared groups and failed submit.

The recipe must separate static facade edits from upstream provenance. It cannot
include a catch-all textual replacement or a guessed source offset. A source
digest mismatch fails assembly before any replacement. The current inventory
describes initial C6 query/navigation and Figure-session creation boundaries;
later C7 range/text/geometry boundaries must be added explicitly as their native
protocols are implemented.

The product provider is device-independent `NativeFigureSession`. Facade calls
never route back into the deleted Python numerical implementations. Official
Matplotlib remains available only in the independent oracle environment. The
builder's deletion check is necessary but insufficient: standard callable API and
dynamic first-frame/query/event guards remain the acceptance authority.
