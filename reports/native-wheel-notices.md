# Native notices in wheel artifacts

The project declares its existing native source licenses and notices through project.license-files. This includes the retained Matplotlib, CPython, pygfx and NumPy notices used by the native components. Optional rendering builds use the same declaration. The project ownership/license expression is unchanged.

The pinned Maturin 1.16.0 implementation resolves these globs as metadata license files: https://github.com/PyO3/maturin/blob/v1.16.0/src/metadata.rs#L400-L421 . The artifact check verifies every declared source file against both the wheel License-File metadata entries and original archive bytes, recording their SHA-256 values.

Run tools/native_license_bundle.py --wheel <unmodified-wheel> --report <output.json>. The next clean release build records the actual packaging result alongside its source/binary identity; this configuration commit alone does not claim that artifact acceptance has run.
