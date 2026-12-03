# Figure-owned scene primitive inputs

3D scene intake now owns complete active order, line/scatter/mesh coordinates,
mesh indices and visual style in the CPU Figure model. Camera, layout and all
primitive updates are parsed before one atomic input publication. Malformed
geometry/membership in any scene prevents the entire input batch from publishing.
Numerically invalid GPU data can be received but remains pending when preparation
fails, preserving accepted revisions and pixels. Retrying without repeating a
payload uses that received input; correction or removal explicitly replaces it.

Unchanged scene declarations retain their Arc identity and domain stamps.
Style-only line updates retain the existing coordinate Arc and change Style;
new coordinates change Data; active membership/order changes Structure. Source
payloads are copied only when explicitly supplied. Stable frames compare input
handles and bounded metadata, without scanning the point arrays. Host mutation
after capture cannot change that frame's coordinates, colors, indices or order.
Scene identity and item clipping also become typed frame entries before viewport
conversion callbacks; downstream solving does not re-read the Python scene entry.

GPU scene objects hold the same primitive handles as the Figure snapshot. Stable
handles skip replacement; line restyles reuse resident source geometry. The
existing SceneDelta transaction rolls back the resource and its input handle
together on failure. A fresh renderer attached to the same CPU Figure can build
its resources from owned geometry without requesting another host payload.
Hidden view updates remain pending until their content is demanded. Scene Data
and Style are acknowledged only with successful on-target scene submission.

The standard Artist adapter's deltas are relative to its last accepted source
snapshot. A bounded declaration journal remains set after any unaccepted change
or membership attempt, including failure in a later view. The next preparation
redeclares complete desired geometry until acceptance. This makes an undo to the
last visible data overwrite a newer received-but-failed native input. Stable and
camera-only frames leave the journal idle. The journal stores no coordinate copy
and does not discard native pending input or perform an old-solver fallback.

The Python adapter still extracts standard Artist input and declares changed
geometry. Moving its source-revision/identity bookkeeping, remaining range,
tick/text/layout dispatch, target/font ownership and the full C7–C9 gates remains
required. This input-ownership change does not claim complete native scheduling
or a whole-frame timing result.
