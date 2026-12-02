use warp_util::host_id::HostId;
use warp_util::local_or_remote_path::LocalOrRemotePath;

use super::{SkillConversionError, SkillPathOrigin, collapse_slashes};

#[test]
fn local_origin_normalizes_double_leading_slash() {
    let result = SkillPathOrigin::Local
        .location_for_path("//workspace/common-skills/.agents/skills/deploy/SKILL.md")
        .expect("double-slash path should be accepted");

    let LocalOrRemotePath::Local(path) = result else {
        panic!("expected a local path");
    };
    assert_eq!(
        path.to_str().unwrap(),
        "/workspace/common-skills/.agents/skills/deploy/SKILL.md"
    );
}

#[test]
fn local_origin_normalizes_multiple_slashes() {
    let result = SkillPathOrigin::Local
        .location_for_path("///workspace///skills///SKILL.md")
        .expect("multi-slash path should be accepted");

    let LocalOrRemotePath::Local(path) = result else {
        panic!("expected a local path");
    };
    assert_eq!(path.to_str().unwrap(), "/workspace/skills/SKILL.md");
}

#[test]
fn local_origin_preserves_normal_absolute_path() {
    let result = SkillPathOrigin::Local
        .location_for_path("/workspace/.agents/skills/deploy/SKILL.md")
        .expect("normal path should be accepted");

    let LocalOrRemotePath::Local(path) = result else {
        panic!("expected a local path");
    };
    assert_eq!(
        path.to_str().unwrap(),
        "/workspace/.agents/skills/deploy/SKILL.md"
    );
}

#[test]
fn restored_display_origin_normalizes_double_leading_slash() {
    let result = SkillPathOrigin::RestoredDisplayOnly
        .location_for_path("//repo/.agents/skills/deploy/SKILL.md")
        .expect("double-slash path should be accepted");

    let LocalOrRemotePath::Local(path) = result else {
        panic!("expected a local path");
    };
    assert_eq!(
        path.to_str().unwrap(),
        "/repo/.agents/skills/deploy/SKILL.md"
    );
}

#[test]
fn remote_origin_preserves_host_identity() {
    let host_id = HostId::new("remote-host".to_string());
    let result = SkillPathOrigin::Remote {
        host_id: host_id.clone(),
    }
    .location_for_path("/repo/.agents/skills/deploy/SKILL.md")
    .expect("remote skill paths should preserve their origin");

    let LocalOrRemotePath::Remote(path) = result else {
        panic!("expected a remote skill path");
    };
    assert_eq!(path.host_id, host_id);
    assert_eq!(path.path.as_str(), "/repo/.agents/skills/deploy/SKILL.md");
}

#[test]
fn remote_origin_preserves_windows_path_encoding() {
    let host_id = HostId::new("remote-host".to_string());
    let result = SkillPathOrigin::Remote {
        host_id: host_id.clone(),
    }
    .location_for_path(r"C:\repo\.codex\skills\deploy\SKILL.md")
    .expect("remote Windows paths should preserve their encoding");

    let LocalOrRemotePath::Remote(path) = result else {
        panic!("expected a remote skill path");
    };
    assert_eq!(path.host_id, host_id);
    assert_eq!(path.path.as_str(), r"C:\repo\.codex\skills\deploy\SKILL.md");
}

#[test]
fn unavailable_origin_rejects_path_based_skills() {
    let error = SkillPathOrigin::Unavailable
        .location_for_path("/repo/.agents/skills/deploy/SKILL.md")
        .expect_err("unavailable origins should not fabricate local paths");

    assert!(matches!(error, SkillConversionError::PathOriginUnavailable));
}

#[test]
fn remote_origin_rejects_relative_paths() {
    let error = SkillPathOrigin::Remote {
        host_id: HostId::new("remote-host".to_string()),
    }
    .location_for_path(".agents/skills/deploy/SKILL.md")
    .expect_err("remote skill paths must be absolute");

    assert!(matches!(error, SkillConversionError::RemotePathInvalid));
}

#[test]
fn collapse_slashes_preserves_non_separator_characters() {
    for (path, expected) in [
        ("", ""),
        ("///", "/"),
        ("skills//deploy///SKILL.md", "skills/deploy/SKILL.md"),
        ("/repo/../skills/./", "/repo/../skills/./"),
        (r"C:\repo\skills\SKILL.md", r"C:\repo\skills\SKILL.md"),
        ("/技能//发布/", "/技能/发布/"),
    ] {
        assert_eq!(collapse_slashes(path), expected, "{path}");
    }
}
