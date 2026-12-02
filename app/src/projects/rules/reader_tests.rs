use futures::executor::block_on;
use warp_util::host_id::HostId;
use warp_util::remote_path::RemotePath;
use warp_util::standardized_path::StandardizedPath;

use super::*;

#[test]
fn local_reads_preserve_request_order_duplicates_and_exact_contents() {
    let directory = tempfile::tempdir().unwrap();
    let agents = directory.path().join("AGENTS.md");
    let warp = directory.path().join("WARP.md");
    std::fs::write(&agents, "规则\r\n").unwrap();
    std::fs::write(&warp, "warp\n\n").unwrap();

    let contents = block_on(read_local_project_rule_contents(vec![
        LocalOrRemotePath::Local(warp.clone()),
        LocalOrRemotePath::Local(agents.clone()),
        LocalOrRemotePath::Local(warp.clone()),
    ]))
    .unwrap();

    assert_eq!(
        contents,
        vec![
            (
                LocalOrRemotePath::Local(warp.clone()),
                "warp\n\n".to_owned()
            ),
            (LocalOrRemotePath::Local(agents), "规则\r\n".to_owned()),
            (LocalOrRemotePath::Local(warp), "warp\n\n".to_owned()),
        ]
    );
}

#[test]
fn local_reads_skip_unreadable_files_without_losing_readable_rules() {
    let directory = tempfile::tempdir().unwrap();
    let readable = directory.path().join("AGENTS.md");
    let missing = directory.path().join("missing.md");
    let invalid = directory.path().join("invalid.md");
    std::fs::write(&readable, "readable").unwrap();
    std::fs::write(&invalid, [0xff, 0xfe]).unwrap();

    let contents = block_on(read_local_project_rule_contents(vec![
        LocalOrRemotePath::Local(missing),
        LocalOrRemotePath::Local(invalid),
        LocalOrRemotePath::Local(directory.path().to_path_buf()),
        LocalOrRemotePath::Local(readable.clone()),
    ]))
    .unwrap();

    assert_eq!(
        contents,
        vec![(LocalOrRemotePath::Local(readable), "readable".to_owned())]
    );
}

#[test]
fn local_reader_rejects_remote_paths_in_a_mixed_batch() {
    let directory = tempfile::tempdir().unwrap();
    let remote = LocalOrRemotePath::Remote(RemotePath::new(
        HostId::new("host-a".to_owned()),
        StandardizedPath::try_new("/repo/AGENTS.md").unwrap(),
    ));

    let result = block_on(read_local_project_rule_contents(vec![
        LocalOrRemotePath::Local(directory.path().join("AGENTS.md")),
        remote,
    ]));

    assert!(result.is_err());
}

#[test]
fn local_reader_accepts_an_empty_batch() {
    assert_eq!(
        block_on(read_local_project_rule_contents(Vec::new())).unwrap(),
        Vec::new()
    );
}
