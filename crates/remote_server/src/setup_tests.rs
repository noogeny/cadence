use super::*;

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn true_binary() -> &'static str {
    if cfg!(target_os = "macos") {
        "/usr/bin/true"
    } else {
        "/bin/true"
    }
}

fn platform(os: RemoteOs, arch: RemoteArch) -> RemotePlatform {
    RemotePlatform { os, arch }
}

fn elf_header(machine: u16) -> Vec<u8> {
    let mut header = vec![0; 64];
    header[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    header[16..18].copy_from_slice(&2u16.to_le_bytes());
    header[18..20].copy_from_slice(&machine.to_le_bytes());
    header
}

fn macho_header(cpu: u32) -> Vec<u8> {
    let mut header = vec![0; 32];
    header[..4].copy_from_slice(&[0xcf, 0xfa, 0xed, 0xfe]);
    header[4..8].copy_from_slice(&cpu.to_le_bytes());
    header[12..16].copy_from_slice(&2u32.to_le_bytes());
    header
}

#[test]
fn uname_parsing_accepts_native_platform_aliases_after_shell_output() {
    assert_eq!(
        parse_uname_output("shell banner\nLinux amd64\n").unwrap(),
        platform(RemoteOs::Linux, RemoteArch::X86_64)
    );
    assert_eq!(
        parse_uname_output("Darwin arm64").unwrap(),
        platform(RemoteOs::MacOs, RemoteArch::Aarch64)
    );
}

#[test]
fn uname_parsing_rejects_unsupported_platforms() {
    assert!(matches!(
        parse_uname_output("FreeBSD x86_64"),
        Err(crate::transport::Error::UnsupportedOs { .. })
    ));
    assert!(matches!(
        parse_uname_output("Linux riscv64"),
        Err(crate::transport::Error::UnsupportedArch { .. })
    ));
    assert!(parse_uname_output("").is_err());
}

#[test]
fn preinstall_parsing_preserves_glibc_compatibility_checks() {
    let result = PreinstallCheckResult::parse(
        "status=unsupported\nreason=glibc_too_old\nlibc_family=glibc\nlibc_version=2.28\nrequired_glibc=2.31\n",
    );

    assert_eq!(
        result.status,
        PreinstallStatus::Unsupported {
            reason: UnsupportedReason::GlibcTooOld {
                detected: GlibcVersion::new(2, 28),
                required: GlibcVersion::new(2, 31),
            },
        }
    );
    assert!(!result.is_supported());
}

#[test]
fn preinstall_parsing_keeps_unknown_probe_results_distinct() {
    let result = PreinstallCheckResult::parse("status=unknown\nfuture_key=value\n");

    assert_eq!(result.status, PreinstallStatus::Unknown);
    assert_eq!(result.libc, RemoteLibc::Unknown);
    assert!(result.is_supported());
}

#[test]
fn linux_worker_headers_require_matching_architecture_and_format() {
    let target = platform(RemoteOs::Linux, RemoteArch::Aarch64);

    assert!(target.matches_executable_header(&elf_header(183)));
    assert!(!target.matches_executable_header(&elf_header(62)));
    assert!(!target.matches_executable_header(&macho_header(0x0100000c)));
    assert!(!target.matches_executable_header(b"#!/bin/sh\nexit 0\n"));
}

#[test]
fn mac_worker_headers_require_matching_architecture_and_executable_type() {
    let target = platform(RemoteOs::MacOs, RemoteArch::X86_64);
    let mut library = macho_header(0x01000007);
    library[12..16].copy_from_slice(&6u32.to_le_bytes());

    assert!(target.matches_executable_header(&macho_header(0x01000007)));
    assert!(!target.matches_executable_header(&macho_header(0x0100000c)));
    assert!(!target.matches_executable_header(&elf_header(62)));
    assert!(!target.matches_executable_header(&library));
}

#[test]
fn universal_macos_headers_select_only_an_advertised_architecture() {
    let mut header = vec![0; 48];
    header[..4].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe]);
    header[4..8].copy_from_slice(&2u32.to_be_bytes());
    header[8..12].copy_from_slice(&0x01000007u32.to_be_bytes());
    header[28..32].copy_from_slice(&0x0100000cu32.to_be_bytes());

    assert!(platform(RemoteOs::MacOs, RemoteArch::X86_64).matches_executable_header(&header));
    assert!(platform(RemoteOs::MacOs, RemoteArch::Aarch64).matches_executable_header(&header));
    assert!(!platform(RemoteOs::Linux, RemoteArch::Aarch64).matches_executable_header(&header));
}

#[test]
fn executable_header_checks_reject_truncated_or_unbounded_fat_tables() {
    let mut header = vec![0; 48];
    header[..4].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe]);
    header[4..8].copy_from_slice(&33u32.to_be_bytes());
    let target = platform(RemoteOs::MacOs, RemoteArch::Aarch64);

    assert!(!target.matches_executable_header(&header));
    header[4..8].copy_from_slice(&2u32.to_be_bytes());
    assert!(!target.matches_executable_header(&header[..12]));
    assert!(
        !platform(RemoteOs::Linux, RemoteArch::X86_64)
            .matches_executable_header(&elf_header(62)[..20])
    );
}

#[test]
fn daemon_identity_partition_does_not_share_user_data() {
    assert_ne!(
        remote_server_daemon_dir("user-a"),
        remote_server_daemon_dir("user-b")
    );
    assert_ne!(
        remote_server_daemon_data_dir("user-a"),
        remote_server_daemon_data_dir("user-b")
    );
    assert_eq!(
        remote_server_daemon_data_dir("user/host"),
        "~/.cadence/remote-server/user%2Fhost/data"
    );
    assert_eq!(
        remote_server_daemon_data_dir(""),
        "~/.cadence/remote-server/empty/data"
    );
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn binary_check_rejects_an_executable_that_is_not_the_expected_cadence_version() {
    let directory = std::env::temp_dir().join(format!("cadence-check-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&directory).unwrap();
    let worker = directory.join("cadence");
    std::fs::copy(true_binary(), &worker).unwrap();
    let script = format!(
        "{}\ncheck_cadence_worker {}",
        worker_check_script(),
        shell_path(worker.to_str().unwrap())
    );

    let output = command::blocking::Command::new("bash")
        .arg("-c")
        .arg(script)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&directory).unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Cadence worker version mismatch"));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn failed_worker_verification_preserves_existing_binary_and_user_files() {
    let directory =
        std::env::temp_dir().join(format!("cadence install '& {}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&directory).unwrap();
    let binary = directory.join(remote_server_binary().strip_prefix("~/").unwrap());
    std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
    std::fs::write(&binary, "previous worker").unwrap();
    let user_file = directory.join(".warp/user-file");
    std::fs::create_dir(user_file.parent().unwrap()).unwrap();
    std::fs::write(&user_file, "user data").unwrap();
    let staging_directory = format!("{}/.install-{}", remote_server_dir(), uuid::Uuid::new_v4());
    let prepare = command::blocking::Command::new("bash")
        .arg("-c")
        .arg(prepare_install_script(&staging_directory))
        .env("HOME", &directory)
        .output()
        .unwrap();
    assert!(prepare.status.success());
    let staging_binary = format!("{staging_directory}/cadence");
    let staged_path = directory.join(staging_binary.strip_prefix("~/").unwrap());
    std::fs::copy(true_binary(), &staged_path).unwrap();
    let uname = command::blocking::Command::new("uname")
        .arg("-sm")
        .output()
        .unwrap();
    let platform = parse_uname_output(&String::from_utf8_lossy(&uname.stdout)).unwrap();

    let output = command::blocking::Command::new("bash")
        .arg("-c")
        .arg(install_script(&staging_binary, &platform))
        .env("HOME", &directory)
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert_eq!(std::fs::read_to_string(&binary).unwrap(), "previous worker");
    assert_eq!(std::fs::read_to_string(&user_file).unwrap(), "user data");
    assert!(!staged_path.exists());
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn linux_worker_headers_reject_relocatable_objects_and_foreign_os_abis() {
    let mut object = elf_header(62);
    object[16..18].copy_from_slice(&1u16.to_le_bytes());
    let mut foreign = elf_header(62);
    foreign[7] = 9;
    let target = platform(RemoteOs::Linux, RemoteArch::X86_64);

    assert!(!target.matches_executable_header(&object));
    assert!(!target.matches_executable_header(&foreign));
}
