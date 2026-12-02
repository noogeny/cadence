use clap::error::ErrorKind;
use clap_complete::aot::Shell;

use super::*;

#[test]
fn parses_state_import_as_a_local_command_with_a_required_backup() {
    let args =
        Args::try_parse_from(["cadence", "import-state", "/exports/state backup.sqlite"]).unwrap();
    let Some(Command::ImportState { backup }) = args.command() else {
        panic!("expected import-state");
    };
    assert_eq!(backup, Path::new("/exports/state backup.sqlite"));
    assert!(args.command().unwrap().prints_to_stdout());
    assert!(Args::try_parse_from(["cadence", "import-state"]).is_err());
}

#[test]
fn parses_desktop_file_urls_without_a_command() {
    let args = Args::try_parse_from([
        "cadence",
        "--",
        "file:///tmp/project%20one",
        "cadence://action/new_tab?path=/tmp/project",
    ])
    .unwrap();

    assert!(args.command().is_none());
    assert_eq!(args.app_args().urls.len(), 2);
    assert_eq!(
        args.app_args().urls[0].as_str(),
        "file:///tmp/project%20one"
    );
    assert_eq!(
        args.app_args().urls[1].as_str(),
        "cadence://action/new_tab?path=/tmp/project"
    );
    assert_eq!(args.into_app_args().urls.len(), 2);
}

#[test]
fn preserves_parent_flag() {
    let args = Args::try_parse_from(["cadence", "--parent-pid=42"]).unwrap();

    assert_eq!(args.app_args().parent.pid, Some(42));
}

#[test]
fn app_args_can_be_flattened_by_another_launcher() {
    #[derive(Parser)]
    struct Launcher {
        #[command(flatten)]
        args: AppArgs,
    }

    let launcher =
        Launcher::try_parse_from(["launcher", "--parent-pid", "42", "file:///tmp/project"])
            .unwrap();

    assert_eq!(launcher.args.parent.pid, Some(42));
    assert_eq!(launcher.args.urls[0].as_str(), "file:///tmp/project");
}

#[cfg(unix)]
#[test]
fn parses_terminal_server_parent_contract() {
    let args =
        Args::try_parse_from(["cadence", "--debug", "terminal-server", "--parent-pid=42"]).unwrap();

    let Some(Command::Worker(WorkerCommand::TerminalServer(worker))) = args.command() else {
        panic!("expected terminal-server");
    };
    assert_eq!(worker.parent.pid, Some(42));
    assert!(args.debug());
    assert_eq!(terminal_server_subcommand(), "terminal-server");
    assert!(is_worker_invocation("terminal-server"));
    assert!(parent_flag().starts_with("--parent-pid="));
}

#[test]
fn parses_proxy_identity_without_splitting_it() {
    let args = Args::try_parse_from([
        "cadence",
        "remote-server-proxy",
        "--identity-key",
        "user@example.com/ssh host",
    ])
    .unwrap();

    let Some(Command::Worker(WorkerCommand::RemoteServerProxy(worker))) = args.command() else {
        panic!("expected remote-server-proxy");
    };
    assert_eq!(worker.identity_key, "user@example.com/ssh host");
    assert!(is_worker_invocation("remote-server-proxy"));
}

#[test]
fn parses_daemon_identity() {
    let args = Args::try_parse_from([
        "cadence",
        "remote-server-daemon",
        "--identity-key",
        "local-fixture",
    ])
    .unwrap();

    let Some(Command::Worker(WorkerCommand::RemoteServerDaemon(worker))) = args.command() else {
        panic!("expected remote-server-daemon");
    };
    assert_eq!(worker.identity_key, "local-fixture");
    assert!(is_worker_invocation("remote-server-daemon"));
}

#[test]
fn preserves_empty_proxy_identity_default() {
    let args = Args::try_parse_from(["cadence", "remote-server-proxy"]).unwrap();

    let Some(Command::Worker(WorkerCommand::RemoteServerProxy(worker))) = args.command() else {
        panic!("expected remote-server-proxy");
    };
    assert_eq!(worker.identity_key, "");
}

#[test]
fn parses_ripgrep_worker_flags_and_literal_pattern() {
    let args = Args::try_parse_from([
        "cadence",
        "ripgrep-search",
        "--parent-pid=42",
        "--ignore-case",
        "--multiline",
        "--",
        "-pattern",
        "/tmp/project one",
        "/tmp/project-two",
    ])
    .unwrap();

    let Some(Command::Worker(WorkerCommand::RipgrepSearch {
        parent,
        ignore_case,
        multiline,
        pattern,
        paths,
    })) = args.command()
    else {
        panic!("expected ripgrep-search");
    };
    assert_eq!(parent.pid, Some(42));
    assert!(*ignore_case);
    assert!(*multiline);
    assert_eq!(pattern, "-pattern");
    assert_eq!(paths.len(), 2);
    assert_eq!(paths[0].as_path(), Path::new("/tmp/project one"));
    assert_eq!(paths[1].as_path(), Path::new("/tmp/project-two"));
    assert_eq!(ripgrep_search_subcommand(), "ripgrep-search");
    assert!(is_worker_invocation("ripgrep-search"));
}

#[test]
fn rejects_removed_cloud_sdk_commands() {
    assert!(Args::try_parse_from(["cadence", "agent", "run"]).is_err());
    assert!(Args::try_parse_from(["cadence", "artifact", "download"]).is_err());
    assert!(Args::try_parse_from(["cadence", "run", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "task", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "environment", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "environment-checkout"]).is_err());
    assert!(Args::try_parse_from(["cadence", "federate"]).is_err());
    assert!(Args::try_parse_from(["cadence", "provider", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "integration", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "schedule", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "secret", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "api-key", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "runner", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "mcp", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "model", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "memory-store", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "memory", "list"]).is_err());
    assert!(Args::try_parse_from(["cadence", "harness-support"]).is_err());
    assert!(Args::try_parse_from(["cadence", "login"]).is_err());
    assert!(Args::try_parse_from(["cadence", "logout"]).is_err());
    assert!(Args::try_parse_from(["cadence", "whoami"]).is_err());
}

#[test]
fn rejects_cloud_configuration_flags() {
    let api_key = Args::try_parse_from(["cadence", "--api-key", "obsolete"]).unwrap_err();
    let server =
        Args::try_parse_from(["cadence", "--server-root-url", "https://example.com"]).unwrap_err();
    let websocket =
        Args::try_parse_from(["cadence", "--ws-server-url", "wss://example.com"]).unwrap_err();
    let sharing = Args::try_parse_from([
        "cadence",
        "--session-sharing-server-url",
        "https://example.com",
    ])
    .unwrap_err();

    assert_eq!(api_key.kind(), ErrorKind::UnknownArgument);
    assert_eq!(server.kind(), ErrorKind::UnknownArgument);
    assert_eq!(websocket.kind(), ErrorKind::UnknownArgument);
    assert_eq!(sharing.kind(), ErrorKind::UnknownArgument);
}

#[test]
fn rejects_removed_worker_bridges() {
    assert!(!is_worker_invocation("minidump-server"));
    assert!(!is_worker_invocation("acp-bridge"));
    assert!(!is_worker_invocation("computer-use-mcp"));
    assert!(!is_worker_invocation("installation-detection-server"));
    assert!(Args::try_parse_from(["cadence", "minidump-server"]).is_err());
    assert!(Args::try_parse_from(["cadence", "acp-bridge"]).is_err());
    assert!(Args::try_parse_from(["cadence", "computer-use-mcp"]).is_err());
    assert!(Args::try_parse_from(["cadence", "installation-detection-server"]).is_err());
}

#[test]
fn parses_local_diagnostic_long_flag() {
    let args = Args::try_parse_from(["cadence", "--dump-debug-info"]).unwrap();

    assert!(matches!(args.command(), Some(Command::DumpDebugInfo)));
    assert_eq!(dump_debug_info_flag(), "--dump-debug-info");
}

#[test]
fn parses_local_settings_schema_output_path() {
    let args = Args::try_parse_from([
        "cadence",
        "dump-settings-schema",
        "/tmp/cadence-settings.json",
    ])
    .unwrap();

    let Some(Command::DumpSettingsSchema { output_path }) = args.command() else {
        panic!("expected dump-settings-schema");
    };
    assert_eq!(
        output_path.as_deref(),
        Some(Path::new("/tmp/cadence-settings.json"))
    );
}

#[test]
fn help_describes_cadence_without_cloud_sdk_examples() {
    let help = Args::clap_command().render_long_help().to_string();

    assert!(help.contains("Cadence"));
    assert!(help.contains("Local terminal and CLI agent cockpit"));
    assert!(help.contains("https://github.com/noogeny/cadence#readme"));
    assert!(!help.contains("agent run --prompt"));
    assert!(!help.contains("docs.warp.dev"));
}

#[test]
fn version_uses_cadence_product_name() {
    let error = Args::try_parse_from(["cadence", "--version"]).unwrap_err();

    assert_eq!(error.kind(), ErrorKind::DisplayVersion);
    assert!(error.to_string().starts_with("Cadence "));
}

#[test]
fn generates_native_cli_completions_without_cloud_commands() {
    let mut command = Args::clap_command();
    let mut output = Vec::new();

    clap_complete::aot::generate(Shell::Bash, &mut command, "cadence", &mut output);

    let completions = String::from_utf8(output).unwrap();
    assert!(completions.contains("cadence"));
    assert!(completions.contains("completions"));
    assert!(!completions.contains("run-cloud"));
    assert!(!completions.contains("environment-checkout"));
}

#[test]
fn preserves_repository_forge_serialization_for_skill_references() {
    assert_eq!(
        serde_json::to_string(&RepositoryForge::GitHub).unwrap(),
        r#""GITHUB""#
    );
    assert_eq!(
        serde_json::to_string(&RepositoryForge::GitLab).unwrap(),
        r#""GITLAB""#
    );
    assert_eq!(
        serde_json::to_string(&RepositoryForge::AzureDevOps).unwrap(),
        r#""AZURE_DEVOPS""#
    );
    assert_eq!(
        serde_json::from_str::<RepositoryForge>(r#""GITHUB""#).unwrap(),
        RepositoryForge::GitHub
    );
    assert_eq!(
        serde_json::from_str::<RepositoryForge>(r#""GITLAB""#).unwrap(),
        RepositoryForge::GitLab
    );
    assert_eq!(
        serde_json::from_str::<RepositoryForge>(r#""AZURE_DEVOPS""#).unwrap(),
        RepositoryForge::AzureDevOps
    );
}

#[test]
fn preserves_output_format_values() {
    assert_eq!(
        <OutputFormat as ValueEnum>::from_str("json", false).unwrap(),
        OutputFormat::Json
    );
    assert_eq!(
        <OutputFormat as ValueEnum>::from_str("ndjson", false).unwrap(),
        OutputFormat::Ndjson
    );
    assert_eq!(
        <OutputFormat as ValueEnum>::from_str("pretty", false).unwrap(),
        OutputFormat::Pretty
    );
    assert_eq!(
        <OutputFormat as ValueEnum>::from_str("text", false).unwrap(),
        OutputFormat::Text
    );
    assert_eq!(OutputFormat::default(), OutputFormat::Pretty);
}

#[test]
fn preserves_sort_order_values() {
    assert_eq!(
        <SortOrderArg as ValueEnum>::from_str("asc", false).unwrap(),
        SortOrderArg::Asc
    );
    assert_eq!(
        <SortOrderArg as ValueEnum>::from_str("desc", false).unwrap(),
        SortOrderArg::Desc
    );
}

#[cfg(enable_crash_recovery)]
#[test]
fn preserves_crash_recovery_parent_requirement() {
    let error = Args::try_parse_from(["cadence", "--crash-recovery-mechanism", "force-vulkan"])
        .unwrap_err();
    let args = Args::try_parse_from([
        "cadence",
        "--parent-pid=42",
        "--crash-recovery-mechanism",
        "force-vulkan",
    ])
    .unwrap();

    assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
    assert!(matches!(
        args.app_args().crash_recovery_mechanism,
        Some(RecoveryMechanism::ForceVulkan)
    ));
}

#[cfg(windows)]
#[test]
fn preserves_windows_parent_handle_flag() {
    let args = Args::try_parse_from(["cadence", "--parent-handle", "42"]).unwrap();

    assert!(args.app_args().parent.handle.is_some());
}
