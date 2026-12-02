use super::*;

#[cfg(all(feature = "new_tab_styling", feature = "pluggable_notifications"))]
#[test]
fn native_features_are_enabled_without_removed_cloud_flags() {
    let flags = enabled_features();

    assert!(flags.contains(&FeatureFlag::NewTabStyling));
    assert!(flags.contains(&FeatureFlag::PluggableNotifications));
}
