# Figure font snapshots

Frame decoding captures the Figure font generation and its TextService at the
same boundary as the immutable input registry. Ordinary labels, scientific
glyph validation, 3D decoration layout and GPU preparation use that captured
service. Python conversion callbacks may install a later font configuration;
the current frame retains its original configuration and shaping cache.
Renderer text resources synchronize to the captured generation after decode.
Even a dictionary lookup callback before capture can change fonts; reading the
live generation earlier would leave the GPU atlas on a different configuration.

The authority owns one current service. A snapshot shares that service through
Rc; replacement creates a new service, and the old service retires when its last
active snapshot drops. There is no history cache or additional shaping cache.
Cache mutation uses checked RefCell borrows; incompatible reentry returns a
Python error. Figure closure still prevents frame acceptance.

Successful receipts and renderer composition identity expose
`accepted_font_generation`. This is per render target: a nested draw on another
target can accept a newer font generation while the outer frame retains its
captured generation. It does not acknowledge the generic input registry's Font
domain or claim complete native dependency dispatch.

A font change invalidates renderer text resources, but preserves the previous
accepted image. A failed preparation leaves that image and the accepted font
generation intact. Target replacement retains its existing invalidation rules.

`tests/python/native_frame_font_inputs.py` exercises callbacks before label
capture, before label parsing and between labels, scientific glyph generations, 3D decorations,
failed preparation, two nested render targets and unchanged-frame shaping
cache reuse. Both primary font files are DejaVu Sans variants supported by the
existing primary-font declaration contract. The old wheel reproduces mixed
font pixels, premature scientific rejection and loss of the accepted image.

This closes the frame font capture gap only. Global font-domain dependencies,
complete text/layout scheduling, all-target resource pressure and the full
C0–C9 replacement acceptance remain open. Exact artifact identities and results
belong to the accompanying integration acceptance manifest.
