use std::cell::Cell;

use clap::Parser as _;
use warp_core::user_preferences::GetUserPreferences as _;
use warpui_extras::user_preferences::UserPreferences as _;
use warpui_extras::user_preferences::file_backed::FileBackedUserPreferences;
use warpui_extras::user_preferences::toml_backed::TomlBackedUserPreferences;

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

#[test]
fn daemon_regex_initialization_uses_memory_without_opening_persisted_factories() {
    App::test((), |mut app| async move {
        let directory = tempfile::tempdir().unwrap();
        let public_path = directory.path().join("settings.toml");
        let private_path = directory.path().join("private_preferences.json");
        let (public_seed, parse_error) = TomlBackedUserPreferences::new(public_path.clone());
        assert!(parse_error.is_none());
        public_seed
            .write_value("PublicSentinel", "true".to_owned())
            .unwrap();
        FileBackedUserPreferences::new(private_path.clone())
            .unwrap()
            .write_value("PrivateSentinel", "true".to_owned())
            .unwrap();
        let original_public = std::fs::read(&public_path).unwrap();
        let original_private = std::fs::read(&private_path).unwrap();
        let public_calls = Cell::new(0);
        let private_calls = Cell::new(0);
        let mode = LaunchMode::RemoteServerDaemon {
            identity_key: "isolated-worker".to_owned(),
        };

        let (private, public, error) = init_user_preferences_for_launch(
            &mode,
            || {
                private_calls.set(private_calls.get() + 1);
                ::settings::PrivatePreferences::new(Box::new(
                    FileBackedUserPreferences::new(private_path.clone()).unwrap(),
                ))
            },
            || {
                public_calls.set(public_calls.get() + 1);
                let (preferences, error) = TomlBackedUserPreferences::new(public_path.clone());
                (Box::new(preferences), error)
            },
        );
        assert_eq!(private_calls.get(), 0);
        assert_eq!(public_calls.get(), 0);
        assert!(error.is_none());
        assert!(!public.is_settings_file());
        assert_eq!(public.read_value("PublicSentinel").unwrap(), None);
        assert_eq!(private.read_value("PrivateSentinel").unwrap(), None);
        public
            .write_value("DaemonPublicWrite", "true".to_owned())
            .unwrap();
        private
            .write_value("DaemonPrivateWrite", "true".to_owned())
            .unwrap();
        assert_eq!(
            public.read_value("DaemonPublicWrite").unwrap(),
            Some("true".to_owned())
        );

        let _settings_file = FeatureFlag::SettingsFile.override_enabled(true);
        app.update(|ctx| {
            ctx.add_singleton_model(move |_| ::settings::PublicPreferences::new(public));
            ctx.add_singleton_model(move |_| private);
            ctx.add_singleton_model(|_| ::settings::SettingsManager::default());
            PrivacySettings::register_singleton(ctx);
        });

        app.read(|ctx| {
            let privacy = PrivacySettings::as_ref(ctx);
            assert!(*privacy.has_initialized_default_secret_regexes.value());
            assert!(!privacy.user_secret_regex_list.value().is_empty());
            assert!(
                settings::CustomSecretRegexList::preferences_for_setting(ctx)
                    .read_value(settings::CustomSecretRegexList::storage_key())
                    .unwrap()
                    .is_some()
            );
            assert_eq!(
                ctx.private_user_preferences()
                    .read_value(settings::HasInitializedDefaultSecretRegexes::storage_key())
                    .unwrap(),
                Some("true".to_owned())
            );
            assert_eq!(
                ctx.private_user_preferences()
                    .read_value("DaemonPrivateWrite")
                    .unwrap(),
                Some("true".to_owned())
            );
        });
        assert_eq!(std::fs::read(public_path).unwrap(), original_public);
        assert_eq!(std::fs::read(private_path).unwrap(), original_private);
    });
}

fn assert_launch_uses_real_persisted_preferences(mode: LaunchMode) {
    let directory = tempfile::tempdir().unwrap();
    let public_path = directory.path().join("settings.toml");
    let private_path = directory.path().join("private_preferences.json");
    let public_calls = Cell::new(0);
    let private_calls = Cell::new(0);
    let (private, public, error) = init_user_preferences_for_launch(
        &mode,
        || {
            private_calls.set(private_calls.get() + 1);
            ::settings::PrivatePreferences::new(Box::new(
                FileBackedUserPreferences::new(private_path.clone()).unwrap(),
            ))
        },
        || {
            public_calls.set(public_calls.get() + 1);
            let (preferences, error) = TomlBackedUserPreferences::new(public_path.clone());
            (Box::new(preferences), error)
        },
    );

    assert_eq!(private_calls.get(), 1);
    assert_eq!(public_calls.get(), 1);
    assert!(error.is_none());
    assert!(public.is_settings_file());
    public
        .write_value("PersistedPublicWrite", "true".to_owned())
        .unwrap();
    private
        .write_value("PersistedPrivateWrite", "true".to_owned())
        .unwrap();
    let (reopened_public, error) = TomlBackedUserPreferences::new(public_path);
    assert!(error.is_none());
    assert_eq!(
        reopened_public.read_value("PersistedPublicWrite").unwrap(),
        Some("true".to_owned())
    );
    assert_eq!(
        FileBackedUserPreferences::new(private_path)
            .unwrap()
            .read_value("PersistedPrivateWrite")
            .unwrap(),
        Some("true".to_owned())
    );
}

#[test]
fn gui_launch_keeps_the_persisted_preference_factories() {
    assert_launch_uses_real_persisted_preferences(LaunchMode::App {
        args: Default::default(),
    });
}

#[test]
fn test_launch_keeps_the_existing_preference_factory_policy() {
    assert_launch_uses_real_persisted_preferences(LaunchMode::Test {
        driver: Box::new(None),
        is_integration_test: false,
    });
}

#[test]
fn gui_launch_preserves_toml_parse_errors() {
    let directory = tempfile::tempdir().unwrap();
    let public_path = directory.path().join("settings.toml");
    let private_path = directory.path().join("private_preferences.json");
    std::fs::write(&public_path, "broken = [").unwrap();
    let (_, public, error) = init_user_preferences_for_launch(
        &LaunchMode::App {
            args: Default::default(),
        },
        || {
            ::settings::PrivatePreferences::new(Box::new(
                FileBackedUserPreferences::new(private_path).unwrap(),
            ))
        },
        || {
            let (preferences, error) = TomlBackedUserPreferences::new(public_path.clone());
            (Box::new(preferences), error)
        },
    );

    assert!(public.is_settings_file());
    assert!(error.is_some());
    assert_eq!(std::fs::read_to_string(public_path).unwrap(), "broken = [");
}
