use std::ffi::OsString;

use serial_test::serial;

use super::*;

struct EnvironmentGuard {
    name: &'static str,
    previous: Option<OsString>,
}

impl EnvironmentGuard {
    fn set(name: &'static str, value: Option<&str>) -> Self {
        let previous = std::env::var_os(name);
        // SAFETY: all tests that read or change these variables hold the same serial lock.
        unsafe {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
        Self { name, previous }
    }
}

impl Drop for EnvironmentGuard {
    fn drop(&mut self) {
        // SAFETY: the guard is dropped before its test releases the serial lock.
        unsafe {
            match &self.previous {
                Some(value) => std::env::set_var(self.name, value),
                None => std::env::remove_var(self.name),
            }
        }
    }
}

#[test]
#[serial(isolation_platform_env)]
fn explicit_platform_names_are_recognized() {
    for (value, expected) in [
        ("docker", IsolationPlatformType::Docker),
        ("docker_sandbox", IsolationPlatformType::DockerSandbox),
        ("kubernetes", IsolationPlatformType::Kubernetes),
        ("namespace", IsolationPlatformType::Namespace),
    ] {
        let _environment = EnvironmentGuard::set(WARP_ISOLATION_PLATFORM_ENV, Some(value));
        assert_eq!(platform_from_env(), Some(expected), "{value}");
    }
}

#[test]
#[serial(isolation_platform_env)]
fn unknown_platform_names_do_not_override_detection() {
    for value in ["unknown", "Docker", " docker "] {
        let _environment = EnvironmentGuard::set(WARP_ISOLATION_PLATFORM_ENV, Some(value));
        assert_eq!(platform_from_env(), None, "{value}");
    }
}

#[test]
#[serial(isolation_platform_env)]
fn empty_platform_override_does_not_override_detection() {
    let _environment = EnvironmentGuard::set(WARP_ISOLATION_PLATFORM_ENV, Some(""));
    assert_eq!(platform_from_env(), None);
}

#[test]
#[serial(isolation_platform_env)]
fn unset_platform_override_does_not_override_detection() {
    let _environment = EnvironmentGuard::set(WARP_ISOLATION_PLATFORM_ENV, None);
    assert_eq!(platform_from_env(), None);
}

#[test]
#[serial(isolation_platform_env)]
fn kubernetes_requires_a_nonempty_service_host() {
    for (value, expected) in [(Some("10.0.0.1"), true), (Some(""), false), (None, false)] {
        let _environment = EnvironmentGuard::set("KUBERNETES_SERVICE_HOST", value);
        assert_eq!(kubernetes::is_in_kubernetes(), expected, "{value:?}");
    }
}

#[test]
#[serial(isolation_platform_env)]
fn namespace_environment_marker_does_not_require_reading_a_token() {
    for value in ["", "missing-namespace-token-file"] {
        let _environment = EnvironmentGuard::set("NSC_TOKEN_FILE", Some(value));
        assert!(namespace::is_in_namespace_instance(), "{value}");
    }
}

#[test]
#[serial(isolation_platform_env)]
fn explicit_platform_takes_precedence_and_detection_is_memoized() {
    let _environment = EnvironmentGuard::set(WARP_ISOLATION_PLATFORM_ENV, Some("docker_sandbox"));
    let _namespace_environment = EnvironmentGuard::set("NSC_TOKEN_FILE", Some(""));
    let _kubernetes_environment =
        EnvironmentGuard::set("KUBERNETES_SERVICE_HOST", Some("10.0.0.1"));

    assert_eq!(detect(), Some(IsolationPlatformType::DockerSandbox));

    let _changed_override = EnvironmentGuard::set(WARP_ISOLATION_PLATFORM_ENV, Some("docker"));
    assert_eq!(detect(), Some(IsolationPlatformType::DockerSandbox));
}
