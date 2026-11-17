# 28. Image product integration

This document fixes the final design of the image primitive as it is wired into
the product: its inputs, its state machine, its colour protocol, its feature
gating and what it deliberately does not do.

## 1. Input protocol

An image is one of two payload contracts, chosen by the payload type and never
by a flag:

- **Scalar**: `ImageData::Scalar(Vec<f32>)`, row-major, `rows * cols` long. The
  resident texture is `R32Float`; the shader normalizes and looks the value up
  in a discrete LUT.
- **RGBA8**: `ImageData::Rgba8(Vec<u8>)`, row-major, `rows * cols * 4` long. The
  bytes are **premultiplied and sRGB-encoded** and are uploaded verbatim. The
  shader applies only the scalar alpha. Straight (non-premultiplied) RGBA8 is a
  different representation and is not accepted; the caller must premultiply
  before handing bytes in.

Both contracts share `ImageRequest::validate_layout`, so a second entry point
cannot drop a check the first one has. Lengths use checked arithmetic:
`texel_count` guards `rows * cols`, and `rgba8_byte_len` guards `rows * cols *
4`, which is the product that can actually overflow a 64-bit `usize`.

Every rejection is a typed `ImageError`:

| Condition | Error |
|---|---|
| zero dimension | `EmptyData` |
| scalar length ≠ `rows * cols` | `DataLengthMismatch` |
| RGBA8 length ≠ `rows * cols * 4` | `Rgba8LengthMismatch` |
| payload kind does not match path | `ScalarInputForRgba8Path` / `Rgba8InputForScalarPath` |
| `rows * cols * 4` overflows | `PayloadSizeOverflow` |
| `vmin > vmax` or non-finite | `VminAboveVmax` |
| alpha outside `[0, 1]` | `AlphaOutOfRange` |
| LUT bins outside `[2, 4096]` | `LutSizeOutOfRange` |
| LUT length ≠ `(bins + 3) * 4` | `LutLengthMismatch` |
| non-finite or zero-width extent | `InvalidExtent` |
| bilinear on a nearest path | `UnsupportedPathInterp` |
| handle appears twice in one frame | `DuplicateHandle` |
| removed, foreign or recycled handle | `StaleHandle` |
| region or frame over the texture budget | `UploadBudget` |

Bilinear is named in `InterpMode` so a request for it is a typed reject, never a
nearest draw that reports success.

## 2. Colour protocol

`colors.rs` mirrors `matplotlib.colors.Normalize` and `Colormap.__call__` from
the locked 3.11.2 baseline:

- normalize is `(v - vmin) / (vmax - vmin)`; `vmin == vmax` maps everything to
  bin 0; NaN stays NaN and takes the bad colour, never a clamp.
- quantize multiplies the normalized value by the bin count `N`, pulls a value
  equal to `N` back to `N - 1`, decides under/over/bad on the **pre-truncation**
  value, then truncates. Deciding under after truncation loses small negatives:
  `t = -0.01` with `N = 8` gives `-0.08`, which truncates to 0 and would
  wrongly take bin 0.
- the LUT is `N` colour bins plus three sentinel rows (under, over, bad) read
  through a constant offset. Bytes are sRGB-encoded and premultiplied, which is
  what the product's encoded-premultiplied target stores.

The shader repeats this exactly, including the bit-pattern NaN test, because a
floating comparison would let a NaN through to a clamp on some drivers.

## 3. State machine

`ImageScene` is the CPU authority: it owns the pixels, the style, the extents
and the revisions, and it touches no device. A handle is `(owner, slot,
generation)`, so a removed or recycled slot cannot be addressed by an old
handle.

`ImageRenderer` owns the resident textures. Its state per image is:

- `resident_data` / `resident_style`: the revisions the GPU is **known** to
  hold.
- `prepared_data` / `prepared_style`: the revisions the last `prepare` staged.
- `valid`: whether the resident holds the whole image.
- `last_params`: the params last written, so a stable frame writes nothing.

The frame lifecycle is `prepare → encode → submit → commit`, with
`abort` as the only other exit:

- `prepare_one` stages uploads into the shared `FrameUploads` transaction and
  records the prepared revisions. It never submits, never creates a queue and
  never reads pixels back.
- `commit()` promotes prepared revisions to resident revisions and sets
  `valid = true`. Only after this may a later frame trust the resident.
- `abort()` clears `valid` and `last_params`. The next prepare therefore
  re-uploads the whole image. This is the only recovery that cannot read bytes
  the GPU never received.

The data texture follows `dims` and format only; the LUT texture follows its
row count only. A colormap whose bin count changes rebuilds **only** the LUT and
keeps the data texture and its generation. A view, zoom, norm or same-size LUT
change rewrites only the params uniform, so it uploads zero matrix bytes.

## 4. Upload strategy

A texture write is one `TextureOperation` in the shared collector. The collector
keeps the description and the packed bytes; `pool::encode_slot` lays the payload
out at the 256-byte `COPY_BYTES_PER_ROW_ALIGNMENT` row pitch and encodes one
`copy_buffer_to_texture` inside the frame's own staging slot. Outside a
transaction the collector writes directly to the queue, exactly like the buffer
path.

Two budgets bound a frame:

- `MAX_TEXTURE_FRAME_BYTES = 32 MiB`: the logical bytes a frame may stage.
- `MAX_TEXTURE_OPERATIONS = 64`: the number of texture operations.

A 4096² R32Float image is 64 MiB, twice the byte budget, so it is a typed
`UploadBudget` reject. The existing staging pool (`MAX_SLOT_BYTES = 8 MiB`,
`MAX_TOTAL_BYTES = 16 MiB`) cannot hold that image either, and enlarging it
without evidence would be the wrong fix. The reject is honest; the budget is a
product limit, not a bug.

## 5. Scene integration

`SceneItem::Image(usize)` indexes both `SceneFrame::image_order[i]` (the handle)
and `SceneFrame::image_draws[i]` (extent, clip, alpha). One item carries both, so
the handle index and the draw index cannot drift apart.

`SceneFrame::new(transform, order)` takes two arguments; callers then set
`fills`, `images`, `image_order` and `image_draws`. `prepare()` branches on the
`(fill, image)` cfg tuple, so Image-only, Fill-only and combined builds each
compile without a phantom `FillScene`.

The image scissor comes from the existing `ClipPlan::clip_action(cursor,
handle.slot)` and the depth from `depth_for(cursor)`, so image, fill and stroke
share one painter rule. Consecutive fills with equal scissors still batch;
images and strokes break a fill batch.

## 6. Feature gating

`gpu-image = ["experimental-depth"]`. It is independent of `gpu-fill` and pulls
in no tessellator. The shared scene facility is gated `any(gpu-fill,
gpu-image)`; each primitive's own field and variant keeps its own `cfg`. Every
combination of `default`, `gpu`, `gpu-image`, `gpu-fill`, `gpu-image,gpu-fill`,
`gpu-image,gpu-text` and `gpu-image,gpu-fill,gpu-text` compiles with zero
warnings.

## 7. Out of scope

Bilinear, mipmaps, virtual textures, atlases, `pcolormesh`, image decoding,
formulas and arbitrary path clips are not supported. The CPU RGBA
normalize-colormap path stays an experimental baseline and is not the scalar
product path.
