//! GX-T1 fixed font manifest and its SHA-256 identity.
//!
//! The service never loads OS fonts. Tests and experiments build their
//! manifest from the files in this directory, whose digests are recorded in
//! `manifest.json`. A changed file fails verification instead of silently
//! changing every measurement.

use std::path::{Path, PathBuf};

use plotq_core::text::{FontFaceRecord, FontManifest, FontRole};

/// Directory holding the frozen font files.
///
/// `CARGO_MANIFEST_DIR` is the including crate's root. `tests/fixtures` is
/// shared by the whole workspace, so the path climbs to the workspace root
/// (`src-core/plotq-core` and `experiments/*` are one level below it).
pub fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gx-t1-text")
}

/// Latin primary face: DejaVu Sans Regular, the Matplotlib default.
pub fn dejavu_sans() -> FontFaceRecord {
    FontFaceRecord {
        role: FontRole::Primary,
        family: "DejaVu Sans".to_string(),
        path: fixture_dir().join("DejaVuSans.ttf"),
        sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".to_string(),
        face_index: 0,
        weight: 400,
        license: "Bitstream Vera / DejaVu (see LICENSE_DEJAVU.txt)".to_string(),
        covers_han: false,
    }
}

/// CJK fallback face: SimHei Regular. Supplied locally, never distributed.
pub fn simhei() -> FontFaceRecord {
    FontFaceRecord {
        role: FontRole::Fallback,
        family: "SimHei".to_string(),
        path: fixture_dir().join("SimHei.ttf"),
        sha256: "aa4560dd8fe5645745fed3ffa301c3ca4d6c03cbd738145b613303961ba733b8".to_string(),
        face_index: 0,
        weight: 400,
        license: "Proprietary Microsoft Windows system font; test fixture only".to_string(),
        covers_han: true,
    }
}

/// Manifest with DejaVu Sans first and SimHei as the CJK fallback.
pub fn latin_and_han() -> FontManifest {
    FontManifest::new()
        .with_face(dejavu_sans())
        .expect("DejaVu entry is valid")
        .with_face(simhei())
        .expect("SimHei entry is valid")
}

/// Manifest with DejaVu Sans only; Chinese text must fail.
pub fn latin_only() -> FontManifest {
    FontManifest::new()
        .with_face(dejavu_sans())
        .expect("DejaVu entry is valid")
}
