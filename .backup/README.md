# Local experiment source backup

Snapshot date: 2026-12-05.
This branch preserves the engine main tree plus local experiment source and assets under tmp.
It is an archive branch, separate from maintained engine development on main.

Includes native wave experiments, the frozen Web engine prototype with startup/input fixes,
other local experiment source, manifests, fonts, shaders, and saved scene assets.
Excludes build output, dependency caches, browser profiles, dist packages, and runtime logs.
The source file inventory is in .backup/source-manifest.json.

The frozen Web engine is a historical build input, not an independently maintained engine.
Current behavior and verification boundaries remain in reports/plotq-wasm-size-probe.md.