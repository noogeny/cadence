use super::*;

#[test]
fn formats_codex_subagent_names_and_depth() {
    assert_eq!(
        format_codex_subagent_name("Tesla", "security-check", "/root/security_created_at"),
        "Tesla (security-check)"
    );
    assert_eq!(
        format_codex_subagent_name("Bohr", "default", "/root/review_hotkill_codegen"),
        "Bohr"
    );
    assert_eq!(
        format_codex_subagent_title("", "", "/root/review_hotkill_codegen").as_deref(),
        Some("review_hotkill_codegen")
    );
    let src = r#"{"subagent":{"thread_spawn":{"parent_thread_id":"p1","depth":2,"agent_nickname":"Bohr"}}}"#;
    assert_eq!(parse_depth_from_source(src), Some(2));
}

#[test]
fn truncated_prompt_name_does_not_shadow_real_thread_title() {
    let title = resolve_codex_display_title(
        None,
        Some((
            "检查发布后的服务健康和…".to_owned(),
            "核验 TSP 发布与签发链路".to_owned(),
            "检查发布后的服务健康和实际签发链路是否正常".to_owned(),
        )),
    );

    assert_eq!(title.as_deref(), Some("核验 TSP 发布与签发链路"));
}

#[test]
fn truncated_prompt_titles_leave_terminal_title_fallback_available() {
    let title = resolve_codex_display_title(
        None,
        Some((
            "检查发布后的服务健康和…".to_owned(),
            "检查发布后的服务健康和实际签发链路是否正常".to_owned(),
            "检查发布后的服务健康和实际签发链路是否正常".to_owned(),
        )),
    );

    assert_eq!(title, None);
}

#[test]
fn ascii_ellipsis_prompt_name_does_not_shadow_real_thread_title() {
    let title = resolve_codex_display_title(
        None,
        Some((
            "Check the release...".to_owned(),
            "Verify release health".to_owned(),
            "Check the release and confirm that signing works".to_owned(),
        )),
    );

    assert_eq!(title.as_deref(), Some("Verify release health"));
}

#[test]
fn session_index_prompt_name_does_not_shadow_real_thread_name() {
    let title = resolve_codex_display_title(
        Some("检查发布后的服务健康和…"),
        Some((
            "核验 TSP 发布与签发链路".to_owned(),
            "检查发布后的服务健康和实际签发链路是否正常".to_owned(),
            "检查发布后的服务健康和实际签发链路是否正常".to_owned(),
        )),
    );

    assert_eq!(title.as_deref(), Some("核验 TSP 发布与签发链路"));
}

#[test]
fn explicit_session_index_name_retains_priority() {
    let title = resolve_codex_display_title(
        Some("发布验收总结"),
        Some((
            "旧会话名".to_owned(),
            "检查发布后的服务健康".to_owned(),
            "检查发布后的服务健康".to_owned(),
        )),
    );

    assert_eq!(title.as_deref(), Some("发布验收总结"));
}

#[test]
fn prompt_prefix_without_ellipsis_remains_an_explicit_name() {
    let title = resolve_codex_display_title(
        Some("检查发布后的服务健康"),
        Some((
            String::new(),
            String::new(),
            "检查发布后的服务健康和实际签发链路是否正常".to_owned(),
        )),
    );

    assert_eq!(title.as_deref(), Some("检查发布后的服务健康"));
}

#[test]
fn ellipsis_in_an_unrelated_summary_is_preserved() {
    let title = resolve_codex_display_title(
        Some("继续核验签发链路…"),
        Some((
            String::new(),
            String::new(),
            "检查发布后的服务健康".to_owned(),
        )),
    );

    assert_eq!(title.as_deref(), Some("继续核验签发链路…"));
}

#[test]
fn prompt_comparison_normalizes_whitespace_before_filtering() {
    let title = resolve_codex_display_title(
        Some("Check  the release ..."),
        Some((
            "Check the\nrelease and confirm signing".to_owned(),
            "Verify release health".to_owned(),
            "Check the release and confirm signing".to_owned(),
        )),
    );

    assert_eq!(title.as_deref(), Some("Verify release health"));
}

#[test]
fn session_index_name_is_available_without_database_fields() {
    assert_eq!(
        resolve_codex_display_title(Some("发布验收总结"), None).as_deref(),
        Some("发布验收总结")
    );
}
