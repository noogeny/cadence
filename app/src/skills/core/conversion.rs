#[cfg(test)]
use std::path::PathBuf;

#[cfg(test)]
use thiserror::Error;
use warp_util::host_id::HostId;
#[cfg(test)]
use warp_util::local_or_remote_path::LocalOrRemotePath;
#[cfg(test)]
use warp_util::remote_path::RemotePath;
#[cfg(test)]
use warp_util::standardized_path::StandardizedPath;

#[cfg(test)]
#[derive(Error, Debug)]
enum SkillConversionError {
    #[error("Skill path origin is unavailable")]
    PathOriginUnavailable,
    #[error("Invalid remote skill path")]
    RemotePathInvalid,
}
/// Identifies how a string skill path should be interpreted.
///
/// Local and remote paths keep the session's filesystem identity.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum SkillPathOrigin {
    Local,
    Remote {
        host_id: HostId,
    },
    /// Path identity could not be restored, but the payload already carries the skill
    /// descriptor and content needed to render a historical transcript.
    ///
    /// This intentionally uses a local path wrapper only as a display-compatible identity for
    /// restored conversation UI. Live execution paths should use [`SkillPathOrigin::Local`] or
    /// [`SkillPathOrigin::Remote`] so local/remote provenance is preserved.
    #[cfg(test)]
    RestoredDisplayOnly,
    #[cfg(test)]
    Unavailable,
}

#[cfg(test)]
impl SkillPathOrigin {
    fn location_for_path(
        &self,
        path: impl Into<String>,
    ) -> Result<LocalOrRemotePath, SkillConversionError> {
        let path = path.into();
        match self {
            SkillPathOrigin::Local | SkillPathOrigin::RestoredDisplayOnly => {
                // Normalize the path to collapse duplicate separators (e.g. `//workspace/...`
                // → `/workspace/...`) so skill cache lookups match the filesystem-derived keys.
                // We operate on the raw string rather than using `PathBuf::components().collect()`
                // because the latter re-serialises with platform-specific separators (backslashes
                // on Windows) and treats leading `//` as a UNC prefix on Windows.
                let normalized = collapse_slashes(&path);
                Ok(LocalOrRemotePath::Local(PathBuf::from(normalized)))
            }
            SkillPathOrigin::Remote { host_id } => {
                let path = StandardizedPath::try_new(&path)
                    .map_err(|_| SkillConversionError::RemotePathInvalid)?;
                Ok(LocalOrRemotePath::Remote(RemotePath::new(
                    host_id.clone(),
                    path,
                )))
            }
            SkillPathOrigin::Unavailable => Err(SkillConversionError::PathOriginUnavailable),
        }
    }
}

/// Collapse consecutive `/` separators into a single one.
///
/// Skill paths are always forward-slash POSIX-style paths on all platforms, so we normalise
/// at the string level rather than using [`std::path::PathBuf::components`], which would
/// re-serialise with backslashes on Windows and misinterpret `//prefix` as a UNC path.
#[cfg(test)]
fn collapse_slashes(path: &str) -> String {
    let mut result = String::with_capacity(path.len());
    let mut prev_slash = false;
    for ch in path.chars() {
        if ch == '/' {
            if !prev_slash {
                result.push(ch);
            }
            prev_slash = true;
        } else {
            result.push(ch);
            prev_slash = false;
        }
    }
    result
}

#[cfg(test)]
#[path = "conversion_tests.rs"]
mod tests;
