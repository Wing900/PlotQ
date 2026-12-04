# Provenance

The marker primitive is written for this repository. No third-party source is
vendored.

## Distance functions

The circle, square and triangle signed distance functions in `marker.wgsl`
follow the shapes described in

> Nicolas P. Rougier, "Antialiased 2D vector drawing in real time",
> *Journal of Computer Graphics Techniques*, 2014.

with Matplotlib's marker geometry substituted where the two differ: the square
is axis-aligned with side `size` (so no `sqrt(2)` factor), and the triangle is
Matplotlib's `^` path `(0, 0.5), (-0.5, -0.5), (0.5, -0.5)` in units of `size`.

The coverage profile is a one-pixel linear ramp, chosen because it matches
Agg's area coverage more closely than the paper's Gaussian tail.

## Marker geometry and size

Marker shapes, the `s` to `sqrt(s) * dpi / 72` scale and the face-then-edge
draw order mirror Matplotlib 3.11.2 (`markers.py`, `_CollectionWithSizes`,
`_iter_collection`, `draw_markers`). The baseline commit is recorded in
`identity.json` of the run directory.

## Colour

The sRGB to linear conversion matches the stroke primitive's, which the
product's target contract already fixes. The output is premultiplied
sRGB-encoded, matching `render/core/target/contract.rs`.
