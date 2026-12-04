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

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use cosmic_text::fontdb::{self, Source};
use cosmic_text::{Fallback, FontSystem};
use sha2::{Digest, Sha256};

use super::error::TextError;

/// Role a manifest entry plays in the fallback chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FontRole {
    /// Primary face: shaped first for every run.
    Primary,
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
    owned: Vec<Option<Arc<[u8]>>>,
}

impl FontManifest {
    /// Empty manifest. A service built from it fails on the first measurement.
    pub fn new() -> Self {
        Self {
            faces: Vec::new(),
            owned: Vec::new(),
        }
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
        self.owned.push(None);
        Ok(self)
    }

    /// Append one entry whose bytes travel with the manifest.
    ///
    /// This is the platform-independent companion of [`Self::with_face`]: the
    /// record keeps its `path` as a stable identity and the bytes are read from
    /// memory instead of the filesystem. A browser build uses this entry so it
    /// never reaches `std::fs` or an operating-system font scan.
    ///
    /// # Errors
    ///
    /// Returns the manifest errors of [`Self::with_face`].
    pub fn with_face_bytes(
        mut self,
        face: FontFaceRecord,
        bytes: impl Into<Arc<[u8]>>,
    ) -> Result<Self, TextError> {
        validate_face(&face, &self.faces)?;
        self.faces.push(face);
        self.owned.push(Some(bytes.into()));
        Ok(self)
    }

    /// Owned bytes for entry `index`, when the entry carries its bytes.
    pub fn face_bytes(&self, index: usize) -> Option<&[u8]> {
        self.owned.get(index)?.as_deref()
    }

    /// Whether every entry carries its bytes instead of a filesystem path.
    pub fn owns_all_bytes(&self) -> bool {
        !self.faces.is_empty() && self.owned.iter().all(Option::is_some)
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
    primary_id: fontdb::ID,
    revision: u64,
}

impl ResolvedFonts {
    /// Read, verify and load every manifest entry.
    ///
    /// Entries that carry their own bytes are read from memory; the others are
    /// read from `path`. A service therefore never requires a filesystem for a
    /// manifest built with [`FontManifest::with_face_bytes`].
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
        let mut loaded = BTreeSet::new();

        for (index, face) in manifest.faces().iter().enumerate() {
            let bytes = match manifest.face_bytes(index) {
                Some(bytes) => bytes.to_vec(),
                None => {
                    std::fs::read(&face.path).map_err(|error| TextError::FontUnreadable {
                        role: face.family.clone(),
                        path: face.path.display().to_string(),
                        reason: error.to_string(),
                    })?
                }
            };
            let actual = sha256_hex(&bytes);
            if actual != face.sha256 {
                return Err(TextError::FontHashMismatch {
                    role: face.family.clone(),
                    path: face.path.display().to_string(),
                    expected: face.sha256.clone(),
                    actual,
                });
            }

            let source = Source::Binary(std::sync::Arc::new(bytes));
            let before = db.faces().count();
            db.load_font_source(source);
            let after = db.faces().count();
            if after == before {
                return Err(TextError::FontFaceMissing {
                    role: face.family.clone(),
                    face_index: face.face_index,
                });
            }

            let face_present = db.faces().any(|info| {
                info.index == face.face_index
                    && info.families.iter().any(|(name, _)| name == &face.family)
            });
            if !face_present {
                return Err(TextError::FontFaceMissing {
                    role: face.family.clone(),
                    face_index: face.face_index,
                });
            }

            loaded.insert((face.family.clone(), face.face_index));
            verified.push(face.clone());
        }

        let (allowed, forbidden) = manifest.family_order();
        let fallback = ControlledFallback::new(allowed, forbidden);
        let system =
            FontSystem::new_with_locale_and_db_and_fallback("en-US".to_string(), db, fallback);

        // Manifest identity is fixed for this service. Resolve family/weight
        // once; glyph preparation must not query the font database per glyph.
        let primary_family = verified
            .iter()
            .find(|f| f.role == FontRole::Primary)
            .map(|f| f.family.as_str())
            .unwrap_or_default();
        let query = |family: &str, weight: u16| {
            system.db().query(&fontdb::Query {
                families: &[fontdb::Family::Name(family)],
                weight: fontdb::Weight(weight),
                stretch: fontdb::Stretch::Normal,
                style: fontdb::Style::Normal,
            })
        };
        let primary_id = query(primary_family, 400)
            .or_else(|| system.db().faces().next().map(|f| f.id))
            .unwrap_or(fontdb::ID::dummy());
        let face_ids = verified
            .iter()
            .map(|f| query(&f.family, f.weight).unwrap_or(primary_id))
            .collect();
        let revision = revision_of(&verified);
        Ok(Self {
            system,
            faces: verified,
            face_ids,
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
            .filter(|face| face.role != FontRole::Forbidden)
            .map(|face| face.family.as_str())
            .collect()
    }

    /// Internal access to the owned font system.
    pub(super) fn system_mut(&mut self) -> &mut FontSystem {
        &mut self.system
    }

    /// Database record of a face id.
    pub(super) fn face_info(&self, id: fontdb::ID) -> Option<&fontdb::FaceInfo> {
        self.system.db().face(id)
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
