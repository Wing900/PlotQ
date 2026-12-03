# Native notices in wheel artifacts

The project declares its existing native source licenses and notices through project.license-files. This includes the retained Matplotlib, CPython, pygfx and NumPy notices used by the native components. Optional rendering builds use the same declaration. The project ownership/license expression is unchanged.

The pinned Maturin 1.16.0 implementation resolves these globs as metadata license files: https://github.com/PyO3/maturin/blob/v1.16.0/src/metadata.rs#L400-L421 . The artifact check verifies every declared source file against both the wheel License-File metadata entries and original archive bytes, recording their SHA-256 values.

Run tools/native_license_bundle.py --wheel <unmodified-wheel> --report <output.json>. The next clean release build records the actual packaging result alongside its source/binary identity; this configuration commit alone does not claim that artifact acceptance has run.


The clean release artifact at commit 89d2ee4 passes this check. Its wheel SHA-256 is 98247c509b0a20d6d9eed7d4f77cfa019cb0608b635617363d833c77336dd64d. The exact metadata version, notice paths and matching SHA-256 values are recorded in native-migration-checks/89d2ee4/license-bundle.json; the unchanged wheel build and check logs accompany that report. This result applies to the stated CPU/text artifact.
