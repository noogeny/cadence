mod batch;
mod comment;
pub(crate) mod convert;
mod diff_hunk_parser;
mod flatten;
mod pending_imported;

pub(crate) use batch::{AgentReviewCommentBatch, ReviewCommentBatch, ReviewCommentBatchEvent};
#[cfg(test)]
pub(crate) use comment::ImportedCommentDetails;
pub(crate) use comment::{
    AttachedReviewComment, AttachedReviewCommentTarget, CommentId, CommentOrigin, CurrentHead,
    LineDiffContent,
};
pub(crate) use flatten::attach_pending_imported_comments;
pub(crate) use pending_imported::{
    PendingImportedReviewComment, PendingImportedReviewCommentTarget,
};
