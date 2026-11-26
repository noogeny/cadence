use std::path::PathBuf;

use local_agent_cockpit::{
    BlockedReason, CockpitFilter, CockpitSession, CockpitSessionStatus, WorktreeInfo,
};
use pathfinder_color::ColorU;
use warp_core::ui::icons::Icon;
use warp_core::ui::theme::color::internal_colors;
use warpui::elements::{
    Border, ChildView, ClippedScrollStateHandle, ClippedScrollable, ConstrainedBox, Container,
    CornerRadius, CrossAxisAlignment, Element, Fill, Flex, Hoverable, MainAxisAlignment,
    MainAxisSize, MouseStateHandle, ParentElement, Radius, ScrollbarWidth, Shrinkable, Text, Wrap,
};
use warpui::fonts::{Properties, Weight};
use warpui::platform::Cursor;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{Coords, UiComponent, UiComponentStyles};
use warpui::{
    AppContext, Entity, EntityId, EventContext, FocusContext, SingletonEntity, TypedActionView,
    View, ViewContext, ViewHandle,
};

use super::model::{LocalCockpitModel, LocalCockpitModelEvent};
use crate::appearance::Appearance;
use crate::editor::{EditorView, Event as EditorEvent, SingleLineEditorOptions, TextOptions};
use crate::ui_components::buttons::icon_button_with_color;

#[derive(Clone, Debug)]
pub enum LocalCockpitAction {
    SetFilter(CockpitFilter),
    SelectAgent(String),
    Refresh,
    JumpToNextBlocked,
    OpenConfig,
    FocusSession(EntityId),
    InterruptSession(EntityId),
    OpenDiff {
        path: PathBuf,
        terminal_view_id: Option<EntityId>,
    },
    LaunchInWorktree,
    LaunchHere,
    LaunchInExistingWorktree(PathBuf),
    OpenWorktreeTab(PathBuf),
    RemoveWorktree(PathBuf),
}

#[derive(Clone, Debug)]
pub enum LocalCockpitEvent {
    FocusTerminal {
        terminal_view_id: EntityId,
    },
    InterruptTerminal {
        terminal_view_id: EntityId,
    },
    OpenDiffForPath {
        path: PathBuf,
        terminal_view_id: Option<EntityId>,
    },
    LaunchAgentInNewWorktree {
        agent_id: String,
        repo_dir: PathBuf,
        branch_name: String,
    },
    LaunchAgentInDirectory {
        agent_id: String,
        dir: PathBuf,
    },
    OpenDirectoryInNewTab {
        path: PathBuf,
    },
    RemoveWorktree {
        repo_dir: PathBuf,
        worktree_path: PathBuf,
    },
    OpenCliAgentsConfig,
    JumpToNextBlockedAgent,
}

#[derive(Default)]
struct ButtonMouseStates {
    next_blocked: MouseStateHandle,
    refresh: MouseStateHandle,
    config: MouseStateHandle,
    launch_worktree: MouseStateHandle,
    launch_here: MouseStateHandle,
}

pub struct LocalCockpitView {
    scroll_state: ClippedScrollStateHandle,
    filter: CockpitFilter,
    selected_agent_id: String,
    branch_editor: ViewHandle<EditorView>,
    mouse_states: ButtonMouseStates,
}

impl Entity for LocalCockpitView {
    type Event = LocalCockpitEvent;
}

impl TypedActionView for LocalCockpitView {
    type Action = LocalCockpitAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            LocalCockpitAction::SetFilter(filter) => {
                self.filter = *filter;
                ctx.notify();
            }
            LocalCockpitAction::SelectAgent(agent_id) => {
                self.selected_agent_id = agent_id.clone();
                ctx.notify();
            }
            LocalCockpitAction::Refresh => {
                LocalCockpitModel::handle(ctx).update(ctx, |model, ctx| {
                    model.reload_registry(ctx);
                    model.refresh_worktrees(ctx);
                });
            }
            LocalCockpitAction::JumpToNextBlocked => {
                ctx.emit(LocalCockpitEvent::JumpToNextBlockedAgent);
            }
            LocalCockpitAction::OpenConfig => {
                ctx.emit(LocalCockpitEvent::OpenCliAgentsConfig);
            }
            LocalCockpitAction::FocusSession(terminal_view_id) => {
                ctx.emit(LocalCockpitEvent::FocusTerminal {
                    terminal_view_id: *terminal_view_id,
                });
            }
            LocalCockpitAction::InterruptSession(terminal_view_id) => {
                ctx.emit(LocalCockpitEvent::InterruptTerminal {
                    terminal_view_id: *terminal_view_id,
                });
            }
            LocalCockpitAction::OpenDiff {
                path,
                terminal_view_id,
            } => {
                ctx.emit(LocalCockpitEvent::OpenDiffForPath {
                    path: path.clone(),
                    terminal_view_id: *terminal_view_id,
                });
            }
            LocalCockpitAction::LaunchInWorktree => {
                let branch_name = self.branch_editor.as_ref(ctx).buffer_text(ctx);
                let repo_dir = LocalCockpitModel::as_ref(ctx)
                    .active_repo_root()
                    .or_else(|| LocalCockpitModel::as_ref(ctx).active_directory())
                    .map(PathBuf::from);
                if let Some(repo_dir) = repo_dir {
                    let effective_branch = if branch_name.trim().is_empty() {
                        format!("agent/{}", self.selected_agent_id)
                    } else {
                        branch_name.trim().to_string()
                    };
                    self.branch_editor.update(ctx, |editor, ctx| {
                        editor.clear_buffer(ctx);
                    });
                    ctx.emit(LocalCockpitEvent::LaunchAgentInNewWorktree {
                        agent_id: self.selected_agent_id.clone(),
                        repo_dir,
                        branch_name: effective_branch,
                    });
                }
            }
            LocalCockpitAction::LaunchHere => {
                if let Some(dir) = LocalCockpitModel::as_ref(ctx)
                    .active_directory()
                    .or_else(|| LocalCockpitModel::as_ref(ctx).active_repo_root())
                    .map(PathBuf::from)
                {
                    ctx.emit(LocalCockpitEvent::LaunchAgentInDirectory {
                        agent_id: self.selected_agent_id.clone(),
                        dir,
                    });
                }
            }
            LocalCockpitAction::LaunchInExistingWorktree(path) => {
                ctx.emit(LocalCockpitEvent::LaunchAgentInDirectory {
                    agent_id: self.selected_agent_id.clone(),
                    dir: path.clone(),
                });
            }
            LocalCockpitAction::OpenWorktreeTab(path) => {
                ctx.emit(LocalCockpitEvent::OpenDirectoryInNewTab { path: path.clone() });
            }
            LocalCockpitAction::RemoveWorktree(worktree_path) => {
                if let Some(repo_dir) = LocalCockpitModel::as_ref(ctx)
                    .active_repo_root()
                    .map(PathBuf::from)
                {
                    ctx.emit(LocalCockpitEvent::RemoveWorktree {
                        repo_dir,
                        worktree_path: worktree_path.clone(),
                    });
                }
            }
        }
    }
}

impl LocalCockpitView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let selected_agent_id = {
            let model = LocalCockpitModel::as_ref(ctx);
            model
                .installed_agents()
                .first()
                .copied()
                .or_else(|| model.all_agents().first())
                .map(|a| a.id.clone())
                .unwrap_or_else(|| "claude".to_string())
        };

        let font_family = Appearance::as_ref(ctx).ui_font_family();
        let branch_editor = ctx.add_typed_action_view(|ctx| {
            let options = SingleLineEditorOptions {
                text: TextOptions {
                    font_family_override: Some(font_family),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("branch (e.g. feat/fix-auth)", ctx);
            editor
        });

        ctx.subscribe_to_view(&branch_editor, |me, _, event, ctx| {
            if matches!(event, EditorEvent::Enter) {
                me.handle_action(&LocalCockpitAction::LaunchInWorktree, ctx);
            }
        });

        ctx.subscribe_to_model(&LocalCockpitModel::handle(ctx), |_, _, event, ctx| {
            let LocalCockpitModelEvent::Changed = event;
            ctx.notify();
        });

        Self {
            scroll_state: ClippedScrollStateHandle::default(),
            filter: CockpitFilter::All,
            selected_agent_id,
            branch_editor,
            mouse_states: ButtonMouseStates::default(),
        }
    }

    pub fn focus_branch_input(&mut self, ctx: &mut ViewContext<Self>) {
        ctx.focus(&self.branch_editor);
    }

    fn render_header(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let summary = LocalCockpitModel::as_ref(app).summary();
        let sub_color = theme.sub_text_color(theme.background());

        let title = Text::new_inline("Agent Cockpit", ui_font, 13.)
            .with_color(theme.foreground().into_solid())
            .with_style(Properties {
                weight: Weight::Semibold,
                ..Default::default()
            })
            .finish();

        let mut badges = Flex::row()
            .with_spacing(6.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min);

        if summary.needs_attention > 0 {
            badges = badges.with_child(render_pill(
                &format!("▲ {}", summary.needs_attention),
                ColorU::new(255, 255, 255, 255),
                ColorU::new(217, 119, 6, 255),
                ui_font,
            ));
        }
        if summary.working > 0 {
            badges = badges.with_child(render_pill(
                &format!("● {}", summary.working),
                ColorU::new(255, 255, 255, 255),
                ColorU::new(16, 185, 129, 255),
                ui_font,
            ));
        }

        let next_blocked_tooltip = appearance
            .ui_builder()
            .tool_tip("Jump to next blocked agent".to_string())
            .build()
            .finish();
        let next_blocked_btn = icon_button_with_color(
            appearance,
            Icon::Bell,
            summary.needs_attention > 0,
            self.mouse_states.next_blocked.clone(),
            if summary.needs_attention > 0 {
                ColorU::new(245, 158, 11, 255).into()
            } else {
                sub_color
            },
        )
        .with_tooltip(move || next_blocked_tooltip)
        .build()
        .on_click(|ctx, _, _| {
            ctx.dispatch_typed_action(LocalCockpitAction::JumpToNextBlocked);
        })
        .with_cursor(Cursor::PointingHand)
        .finish();

        let refresh_tooltip = appearance
            .ui_builder()
            .tool_tip("Refresh worktrees & CLI agents".to_string())
            .build()
            .finish();
        let refresh_btn = icon_button_with_color(
            appearance,
            Icon::Refresh,
            false,
            self.mouse_states.refresh.clone(),
            sub_color,
        )
        .with_tooltip(move || refresh_tooltip)
        .build()
        .on_click(|ctx, _, _| {
            ctx.dispatch_typed_action(LocalCockpitAction::Refresh);
        })
        .with_cursor(Cursor::PointingHand)
        .finish();

        let config_tooltip = appearance
            .ui_builder()
            .tool_tip("Edit custom cli_agents.toml".to_string())
            .build()
            .finish();
        let config_btn = icon_button_with_color(
            appearance,
            Icon::Settings,
            false,
            self.mouse_states.config.clone(),
            sub_color,
        )
        .with_tooltip(move || config_tooltip)
        .build()
        .on_click(|ctx, _, _| {
            ctx.dispatch_typed_action(LocalCockpitAction::OpenConfig);
        })
        .with_cursor(Cursor::PointingHand)
        .finish();

        let left = Flex::row()
            .with_spacing(6.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(title)
            .with_child(badges.finish())
            .finish();

        let right = Flex::row()
            .with_spacing(2.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(next_blocked_btn)
            .with_child(refresh_btn)
            .with_child(config_btn)
            .finish();

        Container::new(
            Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(left)
                .with_child(right)
                .finish(),
        )
        .with_padding_bottom(8.)
        .finish()
    }

    fn render_filter_row(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let summary = LocalCockpitModel::as_ref(app).summary();
        let filters = [
            (CockpitFilter::All, format!("All ({})", summary.total)),
            (
                CockpitFilter::NeedsAttention,
                format!("Attention ({})", summary.needs_attention),
            ),
            (
                CockpitFilter::Working,
                format!("Working ({})", summary.working),
            ),
            (CockpitFilter::Done, format!("Done ({})", summary.done)),
        ];

        let mut row = Wrap::row().with_spacing(4.);
        for (filter, label) in filters {
            let active = self.filter == filter;
            let btn = render_chip_button(appearance, &label, active, move |ctx| {
                ctx.dispatch_typed_action(LocalCockpitAction::SetFilter(filter));
            });
            row = row.with_child(btn);
        }

        Container::new(row.finish()).with_padding_bottom(10.).finish()
    }

    fn render_sessions_section(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let model = LocalCockpitModel::as_ref(app);
        let sessions = model.sorted_sessions(self.filter, "");

        let mut col = Flex::column()
            .with_spacing(6.)
            .with_main_axis_size(MainAxisSize::Min);

        if sessions.is_empty() {
            let hint = Container::new(
                Text::new(
                    "No active CLI agent sessions.\nLaunch one below or run claude / codex / gemini / opencode in any terminal.",
                    ui_font,
                    11.,
                )
                .with_color(theme.sub_text_color(theme.background()).into_solid())
                .finish(),
            )
            .with_uniform_padding(10.)
            .with_background(internal_colors::fg_overlay_1(theme))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
            .finish();
            col = col.with_child(hint);
        } else {
            for session in sessions {
                let terminal_id = model.terminal_id_for_session(&session.id);
                col = col.with_child(self.render_session_card(session, terminal_id, appearance));
            }
        }

        Container::new(col.finish()).with_padding_bottom(12.).finish()
    }

    fn render_session_card(
        &self,
        session: &CockpitSession,
        terminal_id: Option<EntityId>,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let (badge_label, badge_bg) = status_badge(&session.status);

        let border_fill: Fill = if session.status.needs_attention() {
            ColorU::new(245, 158, 11, 180).into()
        } else {
            internal_colors::fg_overlay_3(theme).into()
        };

        let header = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(
                Text::new_inline(session.agent_name.clone(), ui_font, 12.)
                    .with_color(theme.foreground().into_solid())
                    .with_style(Properties {
                        weight: Weight::Semibold,
                        ..Default::default()
                    })
                    .finish(),
            )
            .with_child(render_pill(
                badge_label,
                ColorU::new(255, 255, 255, 255),
                badge_bg,
                ui_font,
            ))
            .finish();

        let mut meta_parts = Vec::new();
        if let Some(repo) = session.repo_name.as_deref() {
            meta_parts.push(repo.to_string());
        }
        if let Some(branch) = session.branch.as_deref() {
            let prefix = if session.is_worktree { "WT:" } else { "" };
            meta_parts.push(format!("{prefix}{branch}"));
        }
        if session.dirty_files > 0 {
            meta_parts.push(format!("{} dirty", session.dirty_files));
        }

        let mut card_col = Flex::column()
            .with_spacing(4.)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(header);

        if !meta_parts.is_empty() {
            card_col = card_col.with_child(
                Text::new_inline(meta_parts.join(" · "), ui_font, 10.5)
                    .with_color(theme.sub_text_color(theme.background()).into_solid())
                    .finish(),
            );
        }

        let detail_text = match &session.status {
            CockpitSessionStatus::Blocked { message, .. }
            | CockpitSessionStatus::Failed { message } => message
                .as_deref()
                .or(session.summary.as_deref())
                .or(session.tool_name.as_deref()),
            _ => session.summary.as_deref().or(session.tool_name.as_deref()),
        };

        if let Some(detail) = detail_text {
            let truncated = truncate_label(detail, 72);
            card_col = card_col.with_child(
                Text::new(truncated, ui_font, 11.)
                    .with_color(theme.foreground().into_solid())
                    .finish(),
            );
        }

        let mut actions = Wrap::row().with_spacing(4.);
        if let Some(tid) = terminal_id {
            actions = actions.with_child(render_mini_action(
                appearance,
                "Focus",
                false,
                move |ctx| {
                    ctx.dispatch_typed_action(LocalCockpitAction::FocusSession(tid));
                },
            ));
        }
        if let Some(cwd) = session.cwd.clone() {
            actions = actions.with_child(render_mini_action(
                appearance,
                "Diff",
                false,
                move |ctx| {
                    ctx.dispatch_typed_action(LocalCockpitAction::OpenDiff {
                        path: cwd.clone(),
                        terminal_view_id: terminal_id,
                    });
                },
            ));
        }
        if let Some(tid) = terminal_id
            && matches!(
                session.status,
                CockpitSessionStatus::Working | CockpitSessionStatus::Blocked { .. }
            )
        {
            actions = actions.with_child(render_mini_action(
                appearance,
                "Stop",
                true,
                move |ctx| {
                    ctx.dispatch_typed_action(LocalCockpitAction::InterruptSession(tid));
                },
            ));
        }

        card_col = card_col.with_child(Container::new(actions.finish()).with_padding_top(2.).finish());

        Container::new(card_col.finish())
            .with_uniform_padding(8.)
            .with_background(internal_colors::fg_overlay_1(theme))
            .with_border(Border::all(1.).with_border_fill(border_fill))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
            .finish()
    }

    fn render_launcher_section(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let model = LocalCockpitModel::as_ref(app);

        let section_title = Text::new_inline("Launch CLI Agent", ui_font, 11.5)
            .with_color(theme.sub_text_color(theme.background()).into_solid())
            .with_style(Properties {
                weight: Weight::Semibold,
                ..Default::default()
            })
            .finish();

        let shown = model.ordered_agents().into_iter().take(8);

        let mut agent_chips = Wrap::row().with_spacing(4.);
        for agent in shown {
            let is_selected = self.selected_agent_id == agent.id;
            let label = if agent.installed {
                format!("● {}", agent.display_name)
            } else {
                agent.display_name.clone()
            };
            let agent_id = agent.id.clone();
            agent_chips = agent_chips.with_child(render_chip_button(
                appearance,
                &label,
                is_selected,
                move |ctx| {
                    ctx.dispatch_typed_action(LocalCockpitAction::SelectAgent(agent_id.clone()));
                },
            ));
        }

        let branch_input = Container::new(
            ConstrainedBox::new(ChildView::new(&self.branch_editor).finish())
                .with_min_height(26.)
                .finish(),
        )
        .with_horizontal_padding(8.)
        .with_vertical_padding(4.)
        .with_background(internal_colors::fg_overlay_2(theme))
        .with_border(Border::all(1.).with_border_fill(internal_colors::fg_overlay_3(theme)))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(5.)))
        .finish();

        let has_repo = model.active_repo_root().is_some();
        let launch_wt_btn = appearance
            .ui_builder()
            .button(
                ButtonVariant::Accent,
                self.mouse_states.launch_worktree.clone(),
            )
            .with_text_label(if has_repo {
                "Launch in New Worktree".to_string()
            } else {
                "Launch in New Tab".to_string()
            })
            .with_style(UiComponentStyles {
                font_size: Some(11.5),
                padding: Some(Coords::default().top(5.).bottom(5.).left(10.).right(10.)),
                ..Default::default()
            })
            .build()
            .on_click(move |ctx, _, _| {
                if has_repo {
                    ctx.dispatch_typed_action(LocalCockpitAction::LaunchInWorktree);
                } else {
                    ctx.dispatch_typed_action(LocalCockpitAction::LaunchHere);
                }
            })
            .with_cursor(Cursor::PointingHand)
            .finish();

        let launch_here_btn = appearance
            .ui_builder()
            .button(
                ButtonVariant::Secondary,
                self.mouse_states.launch_here.clone(),
            )
            .with_text_label("Here".to_string())
            .with_style(UiComponentStyles {
                font_size: Some(11.5),
                padding: Some(Coords::default().top(5.).bottom(5.).left(8.).right(8.)),
                ..Default::default()
            })
            .build()
            .on_click(|ctx, _, _| {
                ctx.dispatch_typed_action(LocalCockpitAction::LaunchHere);
            })
            .with_cursor(Cursor::PointingHand)
            .finish();

        let launch_buttons = Flex::row()
            .with_spacing(6.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(Shrinkable::new(1., launch_wt_btn).finish())
            .with_child(launch_here_btn)
            .finish();

        let inner = Flex::column()
            .with_spacing(6.)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(section_title)
            .with_child(agent_chips.finish())
            .with_child(branch_input)
            .with_child(launch_buttons)
            .finish();

        Container::new(inner)
            .with_uniform_padding(8.)
            .with_background(internal_colors::fg_overlay_1(theme))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
            .with_margin_bottom(12.)
            .finish()
    }

    fn render_worktrees_section(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let model = LocalCockpitModel::as_ref(app);

        let repo_label = model
            .active_repo_root()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "No Git Repo".to_string());

        let wt_count = model.active_worktrees().len();
        let heading = if model.is_refreshing_worktrees() {
            format!("Git Worktrees · {repo_label} (syncing…)")
        } else {
            format!("Git Worktrees · {repo_label} ({wt_count})")
        };

        let mut col = Flex::column()
            .with_spacing(6.)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(
                Text::new_inline(heading, ui_font, 11.5)
                    .with_color(theme.sub_text_color(theme.background()).into_solid())
                    .with_style(Properties {
                        weight: Weight::Semibold,
                        ..Default::default()
                    })
                    .finish(),
            );

        if let Some(err) = model.worktree_error() {
            col = col.with_child(
                Text::new(truncate_label(err, 90), ui_font, 10.5)
                    .with_color(ColorU::new(239, 68, 68, 255))
                    .finish(),
            );
        }

        if model.active_worktrees().is_empty() {
            col = col.with_child(
                Text::new(
                    "Open a Git repository in a terminal tab to create and manage parallel agent worktrees.",
                    ui_font,
                    11.,
                )
                .with_color(theme.sub_text_color(theme.background()).into_solid())
                .finish(),
            );
        } else {
            for wt in model.active_worktrees() {
                col = col.with_child(render_worktree_row(wt, appearance));
            }
        }

        col.finish()
    }
}

impl View for LocalCockpitView {
    fn ui_name() -> &'static str {
        "LocalCockpitView"
    }

    fn on_focus(&mut self, focus_ctx: &FocusContext, ctx: &mut ViewContext<Self>) {
        if focus_ctx.is_self_focused() {
            ctx.focus(&self.branch_editor);
        }
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();

        let body = Container::new(
            Flex::column()
                .with_main_axis_size(MainAxisSize::Min)
                .with_child(self.render_header(app))
                .with_child(self.render_filter_row(app))
                .with_child(self.render_sessions_section(app))
                .with_child(self.render_launcher_section(app))
                .with_child(self.render_worktrees_section(app))
                .finish(),
        )
        .with_horizontal_padding(10.)
        .with_vertical_padding(8.)
        .finish();

        ClippedScrollable::vertical(
            self.scroll_state.clone(),
            body,
            ScrollbarWidth::Auto,
            theme.nonactive_ui_detail().into(),
            theme.active_ui_detail().into(),
            Fill::None,
        )
        .finish()
    }
}

fn render_worktree_row(wt: &WorktreeInfo, appearance: &Appearance) -> Box<dyn Element> {
    let theme = appearance.theme();
    let ui_font = appearance.ui_font_family();

    let branch_label = wt.display_branch();
    let tag = if wt.is_main { "MAIN" } else { "WT" };
    let tag_bg = if wt.is_main {
        ColorU::new(59, 130, 246, 220)
    } else {
        ColorU::new(139, 92, 246, 220)
    };

    let mut stats = Vec::new();
    let sha = wt.short_sha();
    if !sha.is_empty() {
        stats.push(sha.to_string());
    }
    let dirty = wt.dirty_files();
    if dirty > 0 {
        stats.push(format!("{dirty} dirty"));
    } else {
        stats.push("clean".to_string());
    }
    if wt.diff_added > 0 || wt.diff_deleted > 0 {
        stats.push(format!("+{}/-{}", wt.diff_added, wt.diff_deleted));
    }

    let path_for_tab = wt.path.clone();
    let path_for_agent = wt.path.clone();
    let path_for_diff = wt.path.clone();
    let path_for_rm = wt.path.clone();

    let mut actions = Wrap::row().with_spacing(4.);
    actions = actions.with_child(render_mini_action(appearance, "Tab", false, move |ctx| {
        ctx.dispatch_typed_action(LocalCockpitAction::OpenWorktreeTab(path_for_tab.clone()));
    }));
    actions = actions.with_child(render_mini_action(appearance, "Agent", false, move |ctx| {
        ctx.dispatch_typed_action(LocalCockpitAction::LaunchInExistingWorktree(
            path_for_agent.clone(),
        ));
    }));
    actions = actions.with_child(render_mini_action(appearance, "Diff", false, move |ctx| {
        ctx.dispatch_typed_action(LocalCockpitAction::OpenDiff {
            path: path_for_diff.clone(),
            terminal_view_id: None,
        });
    }));
    if !wt.is_main {
        actions = actions.with_child(render_mini_action(appearance, "Rm", true, move |ctx| {
            ctx.dispatch_typed_action(LocalCockpitAction::RemoveWorktree(path_for_rm.clone()));
        }));
    }

    let top = Flex::row()
        .with_main_axis_size(MainAxisSize::Max)
        .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
        .with_cross_axis_alignment(CrossAxisAlignment::Center)
        .with_child(
            Text::new_inline(truncate_label(branch_label, 28), ui_font, 11.5)
                .with_color(theme.foreground().into_solid())
                .with_style(Properties {
                    weight: Weight::Medium,
                    ..Default::default()
                })
                .finish(),
        )
        .with_child(render_pill(
            tag,
            ColorU::new(255, 255, 255, 255),
            tag_bg,
            ui_font,
        ))
        .finish();

    let col = Flex::column()
        .with_spacing(3.)
        .with_main_axis_size(MainAxisSize::Min)
        .with_child(top)
        .with_child(
            Text::new_inline(stats.join(" · "), ui_font, 10.)
                .with_color(theme.sub_text_color(theme.background()).into_solid())
                .finish(),
        )
        .with_child(Container::new(actions.finish()).with_padding_top(2.).finish())
        .finish();

    Container::new(col)
        .with_uniform_padding(7.)
        .with_background(internal_colors::fg_overlay_1(theme))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(5.)))
        .finish()
}

fn render_pill(
    text: &str,
    fg: ColorU,
    bg: ColorU,
    font_family: warpui::fonts::FamilyId,
) -> Box<dyn Element> {
    Container::new(
        Text::new_inline(text.to_string(), font_family, 9.5)
            .with_color(fg)
            .with_style(Properties {
                weight: Weight::Semibold,
                ..Default::default()
            })
            .finish(),
    )
    .with_horizontal_padding(5.)
    .with_vertical_padding(1.5)
    .with_background(bg)
    .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
    .finish()
}

fn render_chip_button(
    appearance: &Appearance,
    label: &str,
    active: bool,
    on_click: impl Fn(&mut EventContext) + 'static,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let ui_font = appearance.ui_font_family();
    let (bg, fg) = if active {
        (
            theme.accent().into_solid(),
            ColorU::new(255, 255, 255, 255),
        )
    } else {
        (
            internal_colors::fg_overlay_2(theme).into_solid(),
            theme.foreground().into_solid(),
        )
    };
    let label = label.to_string();

    Hoverable::new(MouseStateHandle::default(), move |_| {
        Container::new(
            Text::new_inline(label.clone(), ui_font, 10.5)
                .with_color(fg)
                .finish(),
        )
        .with_horizontal_padding(7.)
        .with_vertical_padding(3.)
        .with_background(bg)
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
        .finish()
    })
    .on_click(move |ctx, _, _| on_click(ctx))
    .with_cursor(Cursor::PointingHand)
    .finish()
}

fn render_mini_action(
    appearance: &Appearance,
    label: &str,
    danger: bool,
    on_click: impl Fn(&mut EventContext) + 'static,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let ui_font = appearance.ui_font_family();
    let fg = if danger {
        ColorU::new(248, 113, 113, 255)
    } else {
        theme.foreground().into_solid()
    };
    let bg = internal_colors::fg_overlay_2(theme);
    let label = label.to_string();

    Hoverable::new(MouseStateHandle::default(), move |_| {
        Container::new(
            Text::new_inline(label.clone(), ui_font, 10.)
                .with_color(fg)
                .with_style(Properties {
                    weight: Weight::Medium,
                    ..Default::default()
                })
                .finish(),
        )
        .with_horizontal_padding(6.)
        .with_vertical_padding(2.5)
        .with_background(bg)
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
        .finish()
    })
    .on_click(move |ctx, _, _| on_click(ctx))
    .with_cursor(Cursor::PointingHand)
    .finish()
}

fn status_badge(status: &CockpitSessionStatus) -> (&'static str, ColorU) {
    match status {
        CockpitSessionStatus::Blocked { reason, .. } => match reason {
            BlockedReason::PermissionRequest => ("APPROVAL", ColorU::new(217, 119, 6, 255)),
            BlockedReason::QuestionAsked => ("QUESTION", ColorU::new(234, 88, 12, 255)),
            BlockedReason::NeedsInput => ("INPUT", ColorU::new(217, 119, 6, 255)),
        },
        CockpitSessionStatus::Failed { .. } => ("FAILED", ColorU::new(220, 38, 38, 255)),
        CockpitSessionStatus::Working => ("WORKING", ColorU::new(16, 185, 129, 255)),
        CockpitSessionStatus::Idle => ("IDLE", ColorU::new(100, 116, 139, 255)),
        CockpitSessionStatus::Done => ("DONE", ColorU::new(37, 99, 235, 255)),
        CockpitSessionStatus::Cancelled => ("STOPPED", ColorU::new(107, 114, 128, 255)),
    }
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim().replace('\n', " ");
    let count = trimmed.chars().count();
    if count <= max_chars {
        trimmed
    } else {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
