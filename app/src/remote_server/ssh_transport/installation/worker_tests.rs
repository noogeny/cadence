use futures::executor::block_on;
use remote_server::setup::{RemoteArch, RemoteOs};

use super::*;

fn elf_header() -> Vec<u8> {
    let mut header = vec![0; 64];
    header[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    header[16..18].copy_from_slice(&2u16.to_le_bytes());
    header[18..20].copy_from_slice(&62u16.to_le_bytes());
    header
}

#[test]
fn mac_executable_is_not_a_linux_worker() {
    let directory = tempfile::tempdir().unwrap();
    let executable = directory.path().join("cadence");
    std::fs::write(&executable, b"\xcf\xfa\xed\xfe").unwrap();
    let linux = RemotePlatform {
        os: RemoteOs::Linux,
        arch: RemoteArch::X86_64,
    };
    let mac = RemotePlatform {
        os: RemoteOs::MacOs,
        arch: RemoteArch::Aarch64,
    };

    let error = block_on(select_worker(&executable, Some(&mac), &linux)).unwrap_err();

    assert!(
        error
            .to_string()
            .contains("No local Cadence worker for linux/x86_64")
    );
}

#[test]
fn same_platform_prefers_the_current_cadence_executable() {
    let directory = tempfile::tempdir().unwrap();
    let executable = directory.path().join("cadence");
    std::fs::write(&executable, elf_header()).unwrap();
    let linux = RemotePlatform {
        os: RemoteOs::Linux,
        arch: RemoteArch::X86_64,
    };

    let worker = block_on(select_worker(&executable, Some(&linux), &linux)).unwrap();

    assert_eq!(worker, executable);
}

#[test]
fn bundle_candidate_requires_a_matching_binary_header() {
    let directory = tempfile::tempdir().unwrap();
    let executable = directory.path().join("Contents/MacOS/cadence");
    let worker = directory
        .path()
        .join("Contents/Resources/workers/linux-x86_64/cadence");
    std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
    std::fs::create_dir_all(worker.parent().unwrap()).unwrap();
    std::fs::write(&executable, b"\xcf\xfa\xed\xfe").unwrap();
    std::fs::write(&worker, elf_header()).unwrap();
    let linux = RemotePlatform {
        os: RemoteOs::Linux,
        arch: RemoteArch::X86_64,
    };
    let mac = RemotePlatform {
        os: RemoteOs::MacOs,
        arch: RemoteArch::Aarch64,
    };

    assert_eq!(
        block_on(select_worker(&executable, Some(&mac), &linux)).unwrap(),
        worker
    );
    std::fs::write(&worker, b"#!/bin/sh\nexit 0\n").unwrap();
    assert!(block_on(select_worker(&executable, Some(&mac), &linux)).is_err());
}
