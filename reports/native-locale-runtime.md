# Owned Windows locale transport

A separate matplotlib-gx-locale-runtime crate provides a safe slice API for immutable Windows CRT locale codecs. The sole unsafe module owns a _create_locale LC_CTYPE table, bounds all native buffers, restores thread errno on success/failure/drop, and frees the table once. Immutable shared reads support concurrent callers; creation does not modify the process locale. Core and Python bridge unsafe policies are unchanged.

The adapter preserves CPython 3.12.1 Windows behavior: per-wchar encoding rejects supplementary characters, DC80..DCFF can transport escaped raw bytes, strict whole-output decode falls back to escaping every non-ASCII byte on malformed input, and embedded NUL is rejected at this transport boundary. Calendar preprocessing remains responsible for the source formatter's earlier NUL truncation stage. These details distinguish CRT transport from Python cp936 or incremental mbcs decoding.

Independent oracle capture calls PyUnicode_EncodeLocale/PyUnicode_DecodeLocaleAndSize only in tools/locale_codec_oracle.py. No GX code is imported during capture. Five LC_CTYPE resources supply 3,625 encoding and 8,695 decoding observations; seven NUL cases record exact source failures. Four unit groups pass, including error precedence, owned lifetime, thread errno restoration and concurrent reads. Strict all-target Clippy passes. Fixture and environment hashes are in native-locale-codec-oracle.json.

Reproduce: baseline Python tools/locale_codec_oracle.py; cargo test -p matplotlib-gx-locale-runtime --locked --offline; cargo clippy -p matplotlib-gx-locale-runtime --all-targets --locked --offline -- -D warnings. Tests use a dedicated C-drive target.

Mechanism reference: CPython v3.12.1 Python/fileutils.c https://github.com/python/cpython/blob/v3.12.1/Python/fileutils.c and Modules/timemodule.c https://github.com/python/cpython/blob/v3.12.1/Modules/timemodule.c . The new transport contains no copied CPython implementation and no calendar solver.

This is a resource transport foundation. General date resource ingestion and public DateFormatter activation remain pending. Non-Windows targets report an explicit platform error for this Windows-specific adapter; existing pure core calendar code remains platform independent.
