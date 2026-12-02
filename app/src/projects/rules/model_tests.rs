use warp_util::host_id::HostId;
use warp_util::standardized_path::StandardizedPath;
use warpui_core::App;

use super::*;

fn local(path: &str) -> LocalOrRemotePath {
    LocalOrRemotePath::Local(PathBuf::from(path))
}

fn remote(host: &str, path: &str) -> LocalOrRemotePath {
    LocalOrRemotePath::Remote(RemotePath::new(
        HostId::new(host.to_owned()),
        StandardizedPath::try_new(path).unwrap(),
    ))
}

fn insert_rule(
    model: &mut ProjectContextModel,
    root: LocalOrRemotePath,
    path: LocalOrRemotePath,
    content: &str,
) {
    model
        .path_to_rules
        .entry(root)
        .or_default()
        .upsert_rule(&path, content.to_owned());
}

#[test]
fn warp_rule_shadows_agents_rule_in_the_same_directory() {
    let mut model = ProjectContextModel::default();
    insert_rule(
        &mut model,
        local("/repo"),
        local("/repo/AGENTS.md"),
        "agents",
    );
    insert_rule(&mut model, local("/repo"), local("/repo/warp.md"), "warp");

    let result = model
        .find_applicable_project_rules(&local("/repo/src/file.rs"))
        .unwrap();

    assert_eq!(result.active_rules.len(), 1);
    assert_eq!(result.active_rules[0].path, local("/repo/warp.md"));
    assert_eq!(result.active_rules[0].content, "warp");
}

#[test]
fn only_ancestor_rules_are_active() {
    let mut model = ProjectContextModel::default();
    insert_rule(&mut model, local("/repo"), local("/repo/AGENTS.md"), "root");
    insert_rule(
        &mut model,
        local("/repo"),
        local("/repo/src/WARP.md"),
        "src",
    );
    insert_rule(
        &mut model,
        local("/repo"),
        local("/repo/docs/AGENTS.md"),
        "docs",
    );

    let result = model
        .find_applicable_project_rules(&local("/repo/src/file.rs"))
        .unwrap();

    assert_eq!(
        result
            .active_rules
            .iter()
            .map(|rule| rule.content.as_str())
            .collect::<Vec<_>>(),
        vec!["root", "src"]
    );
}

#[test]
fn global_rules_do_not_mark_a_project_initialized() {
    let mut model = ProjectContextModel::default();
    model.global_rules.rules.insert(
        PathBuf::from("/home/.agents/AGENTS.md"),
        ProjectRule {
            path: local("/home/.agents/AGENTS.md"),
            content: "global".to_owned(),
        },
    );

    assert!(
        model
            .find_applicable_project_rules(&local("/repo"))
            .is_none()
    );
    let globals = model.global_rules().collect::<Vec<_>>();
    assert_eq!(globals.len(), 1);
    assert_eq!(globals[0].path, local("/home/.agents/AGENTS.md"));
    assert_eq!(globals[0].content, "global");
}

#[test]
fn project_lookup_does_not_include_global_rules() {
    let mut model = ProjectContextModel::default();
    model.global_rules.rules.insert(
        PathBuf::from("/home/.agents/AGENTS.md"),
        ProjectRule {
            path: local("/home/.agents/AGENTS.md"),
            content: "global".to_owned(),
        },
    );
    insert_rule(
        &mut model,
        local("/repo"),
        local("/repo/AGENTS.md"),
        "project",
    );

    let result = model
        .find_applicable_project_rules(&local("/repo/src"))
        .unwrap();

    assert_eq!(
        result
            .active_rules
            .iter()
            .map(|rule| rule.content.as_str())
            .collect::<Vec<_>>(),
        vec!["project"]
    );
}

#[test]
fn global_snapshot_reads_cached_contents_in_path_order() {
    let mut model = ProjectContextModel::default();
    model.global_rules.rules.insert(
        PathBuf::from("/home/z/AGENTS.md"),
        ProjectRule {
            path: local("/home/z/AGENTS.md"),
            content: "z".to_owned(),
        },
    );
    model.global_rules.rules.insert(
        PathBuf::from("/home/a/AGENTS.md"),
        ProjectRule {
            path: local("/home/a/AGENTS.md"),
            content: "a".to_owned(),
        },
    );

    let globals = model.global_rules().collect::<Vec<_>>();

    assert_eq!(
        globals
            .iter()
            .map(|rule| (rule.path.clone(), rule.content.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (local("/home/a/AGENTS.md"), "a"),
            (local("/home/z/AGENTS.md"), "z")
        ]
    );
}

#[test]
fn project_rules_keep_local_and_remote_host_identities_separate() {
    let mut model = ProjectContextModel::default();
    insert_rule(
        &mut model,
        local("/repo"),
        local("/repo/AGENTS.md"),
        "local",
    );
    insert_rule(
        &mut model,
        remote("host-a", "/repo"),
        remote("host-a", "/repo/AGENTS.md"),
        "a",
    );
    insert_rule(
        &mut model,
        remote("host-b", "/repo"),
        remote("host-b", "/repo/AGENTS.md"),
        "b",
    );

    let local_rules = model
        .find_applicable_project_rules(&local("/repo/src"))
        .unwrap();
    let remote_rules = model
        .find_applicable_project_rules(&remote("host-a", "/repo/src"))
        .unwrap();

    assert_eq!(local_rules.active_rules.len(), 1);
    assert_eq!(local_rules.active_rules[0].content, "local");
    assert_eq!(remote_rules.active_rules.len(), 1);
    assert_eq!(
        remote_rules.active_rules[0].path,
        remote("host-a", "/repo/AGENTS.md")
    );
    assert_eq!(remote_rules.active_rules[0].content, "a");
    assert!(
        model
            .find_applicable_project_rules(&remote("host-c", "/repo"))
            .is_none()
    );
}

#[test]
fn cached_sibling_rules_do_not_become_active_for_the_requested_directory() {
    let mut model = ProjectContextModel::default();
    insert_rule(
        &mut model,
        local("/repo"),
        local("/repo/docs/AGENTS.md"),
        "docs",
    );

    let result = model
        .find_applicable_project_rules(&local("/repo/src"))
        .unwrap();

    assert!(result.active_rules.is_empty());
}

#[test]
fn standing_remote_paths_preserve_host_identity_and_exclude_directories() {
    let repo_id = RepositoryIdentifier::Remote(RemotePath::new(
        HostId::new("host-a".to_owned()),
        StandardizedPath::try_new("/repo").unwrap(),
    ));
    let contents = vec![
        StandingQueryContent::file(StandardizedPath::try_new("/repo/AGENTS.md").unwrap()),
        StandingQueryContent::directory(StandardizedPath::try_new("/repo/src").unwrap()),
    ];

    assert_eq!(
        standing_project_rule_paths(&repo_id, &contents),
        vec![remote("host-a", "/repo/AGENTS.md")]
    );
}

#[test]
fn reconcile_preserves_cached_content_for_still_standing_unreadable_rules() {
    let mut rules = ProjectRules::default();
    rules.upsert_rule(&local("/repo/WARP.md"), "cached".to_owned());

    let rules = ProjectContextModel::reconcile_project_rules(
        vec![local("/repo/WARP.md")],
        Vec::new(),
        rules,
    );

    let mut model = ProjectContextModel::default();
    model.path_to_rules.insert(local("/repo"), rules);
    let result = model
        .find_applicable_project_rules(&local("/repo/src"))
        .unwrap();
    assert_eq!(result.active_rules.len(), 1);
    assert_eq!(result.active_rules[0].path, local("/repo/WARP.md"));
    assert_eq!(result.active_rules[0].content, "cached");
}

#[test]
fn reconcile_removes_missing_warp_rule_and_reveals_agents_rule() {
    let mut rules = ProjectRules::default();
    rules.upsert_rule(&local("/repo/AGENTS.md"), "agents".to_owned());
    rules.upsert_rule(&local("/repo/WARP.md"), "warp".to_owned());

    let rules = ProjectContextModel::reconcile_project_rules(
        vec![local("/repo/AGENTS.md")],
        Vec::new(),
        rules,
    );

    let mut model = ProjectContextModel::default();
    model.path_to_rules.insert(local("/repo"), rules);
    let result = model
        .find_applicable_project_rules(&local("/repo/src"))
        .unwrap();
    assert_eq!(result.active_rules.len(), 1);
    assert_eq!(result.active_rules[0].path, local("/repo/AGENTS.md"));
    assert_eq!(result.active_rules[0].content, "agents");
}

#[test]
fn reconcile_updates_content_and_removes_absent_directories() {
    let mut rules = ProjectRules::default();
    rules.upsert_rule(&local("/repo/AGENTS.md"), "old".to_owned());
    rules.upsert_rule(&local("/repo/deleted/AGENTS.md"), "deleted".to_owned());

    let rules = ProjectContextModel::reconcile_project_rules(
        vec![local("/repo/AGENTS.md")],
        vec![(local("/repo/AGENTS.md"), "new".to_owned())],
        rules,
    );

    let mut model = ProjectContextModel::default();
    model.path_to_rules.insert(local("/repo"), rules);
    let result = model
        .find_applicable_project_rules(&local("/repo/deleted"))
        .unwrap();
    assert_eq!(result.active_rules.len(), 1);
    assert_eq!(result.active_rules[0].path, local("/repo/AGENTS.md"));
    assert_eq!(result.active_rules[0].content, "new");
}

#[test]
fn metadata_cache_replacement_updates_project_lookup() {
    App::test((), |mut app| async move {
        let model = app.add_model(|_| ProjectContextModel::default());
        let repo_id = RepositoryIdentifier::Remote(RemotePath::new(
            HostId::new("host-a".to_owned()),
            StandardizedPath::try_new("/repo").unwrap(),
        ));
        let rule_path = remote("host-a", "/repo/AGENTS.md");
        model.update(&mut app, |model, ctx| {
            let mut rules = ProjectRules::default();
            rules.upsert_rule(&rule_path, "old".to_owned());
            model.apply_project_rules(repo_id.clone(), rules, ctx);
        });
        model.read(&app, |model, _| {
            assert_eq!(
                model
                    .find_applicable_project_rules(&remote("host-a", "/repo/src"))
                    .unwrap()
                    .active_rules[0]
                    .content,
                "old"
            );
        });

        model.update(&mut app, |model, ctx| {
            let existing = model
                .path_to_rules
                .get(&remote("host-a", "/repo"))
                .unwrap()
                .clone();
            let rules = ProjectContextModel::reconcile_project_rules(
                vec![rule_path.clone()],
                vec![(rule_path.clone(), "new".to_owned())],
                existing,
            );
            model.apply_project_rules(repo_id, rules, ctx);
        });

        model.read(&app, |model, _| {
            let result = model
                .find_applicable_project_rules(&remote("host-a", "/repo/src"))
                .unwrap();
            assert_eq!(result.active_rules.len(), 1);
            assert_eq!(
                result.active_rules[0].path,
                remote("host-a", "/repo/AGENTS.md")
            );
            assert_eq!(result.active_rules[0].content, "new");
        });
    });
}

#[test]
fn repository_removal_clears_only_its_host_scoped_cache_and_refresh_generation() {
    App::test((), |mut app| async move {
        let model = app.add_model(|_| ProjectContextModel::default());
        let repo_id = RepositoryIdentifier::Remote(RemotePath::new(
            HostId::new("host-a".to_owned()),
            StandardizedPath::try_new("/repo").unwrap(),
        ));
        model.update(&mut app, |model, ctx| {
            insert_rule(model, local("/repo"), local("/repo/AGENTS.md"), "local");
            insert_rule(
                model,
                remote("host-a", "/repo"),
                remote("host-a", "/repo/AGENTS.md"),
                "a",
            );
            insert_rule(
                model,
                remote("host-b", "/repo"),
                remote("host-b", "/repo/AGENTS.md"),
                "b",
            );
            model.rule_refresh_generations.insert(repo_id.clone(), 7);
            model.rule_refresh_pending.insert(repo_id.clone());

            model.remove_project_rules_for_repo(&repo_id, ctx);
        });

        model.read(&app, |model, _| {
            assert!(
                model
                    .find_applicable_project_rules(&remote("host-a", "/repo"))
                    .is_none()
            );
            assert_eq!(
                model
                    .find_applicable_project_rules(&remote("host-b", "/repo"))
                    .unwrap()
                    .active_rules[0]
                    .content,
                "b"
            );
            assert_eq!(
                model
                    .find_applicable_project_rules(&local("/repo"))
                    .unwrap()
                    .active_rules[0]
                    .content,
                "local"
            );
            assert!(!model.rule_refresh_generations.contains_key(&repo_id));
            assert!(!model.rule_refresh_pending.contains(&repo_id));
        });
    });
}
