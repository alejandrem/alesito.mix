mod create;
mod read;
mod retranscribe;
mod update;
mod upload;

pub use create::{create_transcription, create_transcription_audio};
pub use read::{get_audio, get_job, get_midi, get_notes};
pub use retranscribe::retranscribe_job;
pub use update::update_notes;

pub(super) fn not_found_job() -> crate::error::AppError {
    crate::error::AppError::NotFound("job no encontrado".into())
}
