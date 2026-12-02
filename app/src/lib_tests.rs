use clap::Parser as _;

use super::*;

#[test]
fn launch_modes_select_expected_logging_frontend() {
    let app = LaunchMode::App {
        args: Default::default(),
    };
    let test = LaunchMode::Test {
        driver: Box::new(None),
        is_integration_test: false,
    };

    assert_eq!(app.log_frontend(), LogFrontend::Gui);
    assert_eq!(test.log_frontend(), LogFrontend::Gui);
    assert_eq!(
        LaunchMode::RemoteServerProxy.log_frontend(),
        LogFrontend::Cli
    );
    assert_eq!(
        LaunchMode::RemoteServerDaemon {
            identity_key: "test".to_owned(),
        }
        .log_frontend(),
        LogFrontend::Cli
    );
}

#[test]
fn app_and_test_modes_keep_interactive_window_policies() {
    let app = LaunchMode::App {
        args: Default::default(),
    };
    let test = LaunchMode::Test {
        driver: Box::new(None),
        is_integration_test: true,
    };

    assert!(app.is_gui());
    assert!(!app.is_headless());
    assert!(app.should_start_local_http_server());
    assert_eq!(app.execution_mode(), ExecutionMode::App);
    assert!(test.is_gui());
    assert!(!test.is_headless());
    assert!(test.should_start_local_http_server());
    assert!(test.is_integration_test());
    assert_eq!(test.execution_mode(), ExecutionMode::App);
}

#[test]
fn remote_modes_keep_windowless_policies() {
    let proxy = LaunchMode::RemoteServerProxy;
    let daemon = LaunchMode::RemoteServerDaemon {
        identity_key: "test".to_owned(),
    };

    assert!(!proxy.is_gui());
    assert!(proxy.is_headless());
    assert!(!proxy.should_start_local_http_server());
    assert_eq!(proxy.execution_mode(), ExecutionMode::Sdk);
    assert!(!daemon.is_gui());
    assert!(daemon.is_headless());
    assert!(!daemon.should_start_local_http_server());
    assert_eq!(daemon.execution_mode(), ExecutionMode::RemoteServerDaemon);
}

#[test]
fn remote_modes_keep_protocol_safe_log_destinations() {
    let proxy = LaunchMode::RemoteServerProxy;
    let daemon = LaunchMode::RemoteServerDaemon {
        identity_key: "test".to_owned(),
    };

    assert!(matches!(
        proxy.log_destination(),
        Some(LogDestination::Stderr)
    ));
    assert!(matches!(
        daemon.log_destination(),
        Some(LogDestination::File)
    ));
}

#[test]
fn app_launch_preserves_native_parser_file_urls() {
    let args =
        warp_cli::Args::try_parse_from(["cadence", "--parent-pid=42", "file:///tmp/project%20one"])
            .unwrap();
    let mode = LaunchMode::App {
        args: args.into_app_args(),
    };

    assert_eq!(mode.args().parent.pid, Some(42));
    assert_eq!(mode.args().urls.len(), 1);
    assert_eq!(mode.args().urls[0].as_str(), "file:///tmp/project%20one");
}
