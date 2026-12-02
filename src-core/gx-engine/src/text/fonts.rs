//! Font manifest, SHA-256 verification and the controlled font database.
//!
//! The service never calls `fontdb::Database::load_system_fonts` and never
//! constructs `FontSystem::new()`. Both would pull in OS default fonts and make
//! measurements depend on the machine. Instead the caller supplies a
//! [`FontManifest`] with explicit files, digests, face indices and a fallback
//! order; [`ResolvedFonts`] verifies every digest before a single face is
//! loaded.
//!
//! The manifest is data, not configuration: it is validated once and then
//! treated as immutable identity. Changing a digest, a face index or the
//! fallback order changes the database revision reported by
//! [`ResolvedFonts::revision`], which is part of every shape cache key.

use std::path::PathBuf;

use cosmic_text::fontdb::{self, Source};
use cosmic_text::{Fallback, FontSystem};
use sha2::{Digest, Sha256};

use super::error::TextError;

/// Role a manifest entry plays in the fallback chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FontRole {
    /// Primary face: shaped first for every run.
    Primary,
    /// Metrics-only face, excluded from the declared shaping fallback order.
    Metrics,
    /// Fallback face tried after the primary when a cluster is missing.
    Fallback,
    /// Face that must never be used (documented exclusion).
    Forbidden,
}

impl FontRole {
    /// Stable lowercase name used in manifests and evidence.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Metrics => "metrics",
            Self::Fallback => "fallback",
            Self::Forbidden => "forbidden",
        }
    }
}

/// One verified font file plus the face selected inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFaceRecord {
    /// Role in the fallback chain.
    pub role: FontRole,
    /// Family name used for fallback matching, exactly as the face reports it.
    pub family: String,
    /// Filesystem path the bytes were read from.
    pub path: PathBuf,
    /// Lowercase hex SHA-256 of the file bytes.
    pub sha256: String,
    /// Face index inside the file (`.ttc` collections hold several).
    pub face_index: u32,
    /// Font weight in the OpenType `usWeightClass` scale.
    pub weight: u16,
    /// License identifier recorded for the file.
    pub license: String,
    /// Whether the file carries a CJK (Han) coverage set.
    pub covers_han: bool,
}

/// Declarative font identity: files, digests, faces and fallback order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontManifest {
    faces: Vec<FontFaceRecord>,
}

impl FontManifest {
    /// Empty manifest. A service built from it fails on the first measurement.
    pub fn new() -> Self {
        Self { faces: Vec::new() }
    }

    /// Append one entry. Order is the fallback order.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::InvalidManifest`] for an empty family or digest, a
    /// digest that is not 64 lowercase hex characters, a non-positive weight,
    /// or a second primary entry.
    pub fn with_face(mut self, face: FontFaceRecord) -> Result<Self, TextError> {
        validate_face(&face, &self.faces)?;
        self.faces.push(face);
        Ok(self)
    }

    /// Entries in declaration order.
    pub fn faces(&self) -> &[FontFaceRecord] {
        &self.faces
    }

    /// Whether the manifest declares no faces at all.
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// Role-ordered family list handed to the controlled fallback.
    ///
    /// Primary families come first, then fallback families in declaration
    /// order. Forbidden families are kept separate so they can be excluded.
    pub fn family_order(&self) -> (Vec<String>, Vec<String>) {
        let mut allowed = Vec::new();
        let mut forbidden = Vec::new();
        for face in &self.faces {
            match face.role {
                FontRole::Primary | FontRole::Fallback => allowed.push(face.family.clone()),
                FontRole::Forbidden => forbidden.push(face.family.clone()),
                FontRole::Metrics => {}
            }
        }
        (allowed, forbidden)
    }
}

fn validate_face(face: &FontFaceRecord, existing: &[FontFaceRecord]) -> Result<(), TextError> {
    if face.family.trim().is_empty() {
        return Err(TextError::InvalidManifest {
            reason: "family name must not be empty".to_string(),
        });
    }
    if face.sha256.len() != 64
        || !face
            .sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(TextError::InvalidManifest {
            reason: format!(
                "SHA-256 for '{}' must be 64 lowercase hex characters",
                face.family
            ),
        });
    }
    if face.weight == 0 {
        return Err(TextError::InvalidManifest {
            reason: format!("weight for '{}' must be positive", face.family),
        });
    }
    if face.role == FontRole::Primary
        && existing.iter().any(|other| other.role == FontRole::Primary)
    {
        return Err(TextError::InvalidManifest {
            reason: "a manifest may declare at most one primary face".to_string(),
        });
    }
    Ok(())
}

/// Verified font bytes plus the constructed `FontSystem`.
///
/// The type is the single owner of the font database. It exposes only the
/// revision, the verified records and the internal `FontSystem` handle used by
/// the shaping layer in this module tree.
pub struct ResolvedFonts {
    system: FontSystem,
    faces: Vec<FontFaceRecord>,
    face_ids: Vec<fontdb::ID>,
    vertical_units: Vec<Option<([i16; 3], u16)>>,
    primary_id: fontdb::ID,
    revision: u64,
}

impl ResolvedFonts {
    /// Read, verify and load every manifest entry.
    ///
    /// # Errors
    ///
    /// - [`TextError::FontUnreadable`] when a file cannot be read.
    /// - [`TextError::FontHashMismatch`] when a digest does not match.
    /// - [`TextError::FontFaceMissing`] when the requested face index is absent.
    pub fn load(manifest: &FontManifest) -> Result<Self, TextError> {
        if manifest.is_empty() {
            return Err(TextError::InvalidManifest {
                reason: "manifest declares no faces".to_string(),
            });
        }

        let mut db = fontdb::Database::new();
        let mut verified = Vec::with_capacity(manifest.faces().len());
        let mut face_ids = Vec::with_capacity(manifest.faces().len());
        let mut vertical_units = Vec::with_capacity(manifest.faces().len());

        for face in manifest.faces() {
            let bytes = std::fs::read(&face.path).map_err(|error| TextError::FontUnreadable {
                role: face.family.clone(),
                path: face.path.display().to_string(),
                reason: error.to_string(),
            })?;
            let actual = sha256_hex(&bytes);
            if actual != face.sha256 {
                return Err(TextError::FontHashMismatch {
                    role: face.family.clone(),
                    path: face.path.display().to_string(),
                    expected: face.sha256.clone(),
                    actual,
                });
            }

            if let Some(position) = verified.iter().position(|other: &FontFaceRecord| {
                other.sha256 == face.sha256
                    && other.face_index == face.face_index
                    && other.family == face.family
            }) {
                face_ids.push(face_ids[position]);
                vertical_units.push(vertical_units[position]);
                verified.push(face.clone());
                continue;
            }
            let units = ttf_parser::Face::parse(&bytes, face.face_index)
                .ok()
                .map(|parsed| {
                    let values = if let Some(os2) = parsed.tables().os2 {
                        [
                            os2.typographic_ascender(),
                            os2.typographic_descender(),
                            os2.typographic_line_gap(),
                        ]
                    } else {
                        let hhea = parsed.tables().hhea;
                        [hhea.ascender, hhea.descender, hhea.line_gap]
                    };
                    (values, parsed.units_per_em())
                });
            vertical_units.push(units);
            let source = Source::Binary(std::sync::Arc::new(bytes));
            let loaded_ids = db.load_font_source(source);
            if loaded_ids.is_empty() {
                return Err(TextError::FontFaceMissing {
                    role: face.family.clone(),
                    face_index: face.face_index,
                });
            }

            let loaded_id = loaded_ids.into_iter().find(|id| {
                db.face(*id).is_some_and(|info| {
                    info.index == face.face_index
                        && info.families.iter().any(|(name, _)| name == &face.family)
                })
            });
            let Some(loaded_id) = loaded_id else {
                return Err(TextError::FontFaceMissing {
                    role: face.family.clone(),
                    face_index: face.face_index,
                });
            };

            face_ids.push(loaded_id);
            verified.push(face.clone());
        }

        let (allowed, forbidden) = manifest.family_order();
        let fallback = ControlledFallback::new(allowed, forbidden);
        let system =
            FontSystem::new_with_locale_and_db_and_fallback("en-US".to_string(), db, fallback);

        // Bind each declaration to its exact source/index, including italic
        // metrics faces sharing a family with the primary regular face.
        let primary_id = verified
            .iter()
            .position(|f| f.role == FontRole::Primary)
            .and_then(|position| face_ids.get(position).copied())
            .or_else(|| face_ids.first().copied())
            .unwrap_or(fontdb::ID::dummy());
        let revision = revision_of(&verified);
        Ok(Self {
            system,
            faces: verified,
            face_ids,
            vertical_units,
            primary_id,
            revision,
        })
    }

    /// Verified records in manifest order.
    pub fn faces(&self) -> &[FontFaceRecord] {
        &self.faces
    }

    /// Stable identity of the loaded database.
    ///
    /// Derived from every family, digest, face index and weight in the
    /// manifest, so any real change produces a different revision and
    /// invalidates cached shaping.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Primary family name, or `None` for a manifest without a primary face.
    pub fn primary_family(&self) -> Option<&str> {
        self.faces
            .iter()
            .find(|face| face.role == FontRole::Primary)
            .map(|face| face.family.as_str())
    }

    /// Families the fallback chain may use, in order.
    pub fn allowed_families(&self) -> Vec<&str> {
        self.faces
            .iter()
            .filter(|face| matches!(face.role, FontRole::Primary | FontRole::Fallback))
            .map(|face| face.family.as_str())
            .collect()
    }

    /// Internal access to the owned font system.
    pub(super) fn system_mut(&mut self) -> &mut FontSystem {
        &mut self.system
    }

    /// Database id of the manifest face at `position`.
    ///
    /// The position is the manifest declaration order, which is what
    /// [`super::glyph::GlyphPlacement::face_index`] carries. The database is
    /// resolved at construction so the mapping has exactly one owner; a caller never
    /// re-derives it from a family name.
    pub(super) fn face_id_at(&self, position: u8) -> fontdb::ID {
        self.face_ids
            .get(usize::from(position))
            .copied()
            .unwrap_or(self.primary_id)
    }

    pub(super) fn vertical_units_at(&self, position: usize) -> Option<([i16; 3], u16)> {
        self.vertical_units.get(position).copied().flatten()
    }

    pub(super) fn declared_face_position(&self, id: fontdb::ID) -> Option<usize> {
        self.face_ids.iter().position(|candidate| *candidate == id)
    }

    /// Exact declared resource identity, without a fallback for invalid indices.
    pub(super) fn declared_face_id(&self, position: usize) -> Option<fontdb::ID> {
        self.face_ids.get(position).copied()
    }
}

impl std::fmt::Debug for ResolvedFonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolvedFonts")
            .field("revision", &self.revision)
            .field("faces", &self.faces.len())
            .finish_non_exhaustive()
    }
}

/// Fallback list restricted to the manifest's families.
///
/// Cosmic's platform fallback names OS fonts ("Segoe UI", "Microsoft YaHei
/// UI"). Since the database holds only manifest faces, those names never
/// match; the list is still replaced so the intent is explicit and an OS font
/// can never be reached even if the database is extended later.
struct ControlledFallback {
    common: Vec<&'static str>,
    forbidden: Vec<&'static str>,
}

impl ControlledFallback {
    fn new(allowed: Vec<String>, forbidden: Vec<String>) -> Self {
        Self {
            common: leak_families(allowed),
            forbidden: leak_families(forbidden),
        }
    }
}

fn leak_families(names: Vec<String>) -> Vec<&'static str> {
    names
        .into_iter()
        .map(|name| &*Box::leak(name.into_boxed_str()))
        .collect()
}

impl Fallback for ControlledFallback {
    fn common_fallback(&self) -> &[&'static str] {
        &self.common
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        &self.forbidden
    }

    fn script_fallback(&self, _script: unicode_script::Script, _locale: &str) -> &[&'static str] {
        &[]
    }
}

fn revision_of(faces: &[FontFaceRecord]) -> u64 {
    let mut hasher = Sha256::new();
    for face in faces {
        hasher.update(face.role.as_str().as_bytes());
        hasher.update([0]);
        hasher.update(face.family.as_bytes());
        hasher.update([0]);
        hasher.update(face.sha256.as_bytes());
        hasher.update([0]);
        hasher.update(face.face_index.to_le_bytes());
        hasher.update(face.weight.to_le_bytes());
        hasher.update([0]);
    }
    let digest = hasher.finalize();
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&digest[..8]);
    u64::from_le_bytes(bytes)
}

/// Lowercase hex SHA-256 of a byte slice.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(byte & 0x0f), 16).unwrap_or('0'));
    }
    out
}
