//! CPU-only derived endpoint encoding. GPU residency is tracked separately.
use super::super::prepare::PointScan;
use crate::model::Revision;

#[derive(Clone, Copy)]
pub(crate) struct ShortEncoding {
    pub revision: Revision,
    pub scan: PointScan,
    pub bytes: [u8; 16],
}
