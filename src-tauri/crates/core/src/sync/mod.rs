//! Pure sync engine: per-field hybrid logical clocks, device identity, and
//! peer metadata. No network or async code lives here.

pub mod hlc;
pub mod merge;
pub mod pages;
pub(crate) mod record;
pub mod session;
mod steps;
pub mod store;

pub use hlc::Hlc;
pub use merge::{ApplyReport, Change, Changes, StepChange, StepPart, CONFLICT_SOURCE};
pub use pages::{PageImageMeta, PageSyncRecord, BLOB_CHUNK_BYTES};
pub use session::{
    check_frame_len, decode_frame, encode_frame, Message, Session, BATCH_SIZE, CAP_PAGES,
    CAP_STEPS, MAX_FRAME_BYTES, PROTOCOL_VERSION,
};
pub use store::{Field, Peer};

#[cfg(test)]
mod tests;
