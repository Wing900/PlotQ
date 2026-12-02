# Staged scalar-colormap lookup diagnostics

Standard `Colormap._get_rgba_and_mask` now uses operation-sized CPU owners. `color::indexing` retains copied coordinate data while the facade rereads live N, sentinel, mask, LUT, and alpha declarations at the original source points. `color::array` provides reusable typed clipping, byte multiplication, casting, row selection, alpha assignment, and bad-row clearing. No Python ufunc performs the builtin arithmetic.

The source sequence is explicit: scalar factor conversion, in-place coordinate multiplication, upper-endpoint comparison/assignment, upper-bound declaration, live mask/index finalization, live LUT capture, whole-table byte multiplication/cast, row selection, alpha declaration/clipping/multiplication/assignment, and transparent-bad handling. Each visible operation publishes before the next declaration is read. The local invalid-ignore policy for integer coordinate casting produces no external invalid event.

Byte conversion covers the entire LUT, including unselected rows. A callback during that conversion can mutate the original LUT without altering the already computed byte-table copy. Explicit bad masks retain their original shared storage and are reread for final alpha clearing. Non-byte transparent-bad checks read the original live LUT object after alpha callbacks. Mutable zero-dimensional alpha is read after earlier callbacks. Native ndarray query preserves a replacement LUT's real dtype and byte order; alpha arithmetic retains its own precision.

The existing `ColorLut` convenience mapping delegates signed index selection to the same shared selector, and float scaling now converts the factor to the source precision first. Byte conversion delegates to the common integer conversion primitive. These changes retain one numerical implementation per primitive while keeping renderer convenience APIs available.

## Evidence

90 independent Matplotlib/NumPy policy cases cover binary16/32/64, zero-size Inf multiplication, scale overflow, unused-LUT-row invalid/overflow, explicit-mask NaN suppression, and large binary16 N conversions under ignore/warn/raise/call/log. Exact warning/error messages, callback flags, output values and masks match.

Six test groups pass through both the provider and the unchanged gx.12 static facade: the 90-case oracle; live mask/N/LUT/0D-alpha changes during callbacks; byte-copy and live-mask behavior; alpha conversion changing the transparent bad row; empty queries that still convert scalar alpha; and typed alpha with replaced LUT dtypes. Existing Multivar policy tests, standard color source tests, empty-LUT source tests, all ten core color aggregates and CPU strict Clippy pass. Hashes are recorded in `native-color-lut-diagnostics-checks/manifest.json`.

## Remaining work

LUT construction/gamma, RGB passthrough, Bivar operation publication, normalization and generated transforms still need their own diagnostics integration. Signaling-NaN comparison/clipping behavior, exotic object/complex declarations, arbitrary ndarray-subclass overrides, and all malformed private metadata/text errors remain outside this verified batch. Older internal ScalarMapping convenience methods still require event publication at their own caller boundaries; the standard colormap facade uses the staged owner. No claim of complete color warning coverage is made.
