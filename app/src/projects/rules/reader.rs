use futures::future::{BoxFuture, FutureExt as _};
use warp_util::local_or_remote_path::LocalOrRemotePath;
use warpui_core::AppContext;

use super::model::ProjectRuleContents;
use crate::skills::{
    REMOTE_CONTEXT_MAX_BATCH_BYTES, REMOTE_CONTEXT_MAX_FILE_BYTES, read_remote_text_file_contents,
};

/// Reads exact rule paths from the local filesystem or one remote host.
///
/// Unreadable files are omitted so reconciliation can preserve previously cached rule content.
pub fn read_project_rule_contents(
    paths: Vec<LocalOrRemotePath>,
    ctx: &AppContext,
) -> BoxFuture<'static, anyhow::Result<ProjectRuleContents>> {
    match paths.first() {
        None => futures::future::ready(Ok(Vec::new())).boxed(),
        Some(LocalOrRemotePath::Local(_)) => read_local_project_rule_contents(paths).boxed(),
        Some(LocalOrRemotePath::Remote(_)) => read_remote_text_file_contents(
            paths,
            Some(REMOTE_CONTEXT_MAX_FILE_BYTES),
            Some(REMOTE_CONTEXT_MAX_BATCH_BYTES),
            ctx,
        ),
    }
}

async fn read_local_project_rule_contents(
    paths: Vec<LocalOrRemotePath>,
) -> anyhow::Result<ProjectRuleContents> {
    let local_paths = paths
        .into_iter()
        .map(|path| match path {
            LocalOrRemotePath::Local(path) => Ok(path),
            LocalOrRemotePath::Remote(_) => {
                anyhow::bail!("Local project rule paths include a remote location")
            }
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let mut contents = Vec::new();
    for path in local_paths {
        if let Ok(content) = async_fs::read_to_string(&path).await {
            contents.push((LocalOrRemotePath::Local(path), content));
        }
    }
    Ok(contents)
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod tests;
