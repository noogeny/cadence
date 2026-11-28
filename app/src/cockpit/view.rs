use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use local_agent_cockpit::{
    BlockedReason, CockpitFilter, CockpitProjectGroup, CockpitSession, CockpitSessionStatus,
    SubagentInfo, WorktreeInfo,
};
use pathfinder_color::ColorU;
use warp_core::ui::icons::Icon;
use warp_core::ui::theme::Fill as WarpThemeFill;
use warp_core::ui::theme::color::internal_colors;
use warpui::elements::{
    Border, ChildView, ClippedScrollStateHandle, ClippedScrollable, ConstrainedBox, Container,
    CornerRadius, CrossAxisAlignment, Element, Empty, Fill, Flex, Hoverable, MainAxisAlignment,
    MainAxisSize, MouseStateHandle, ParentElement, Radius, ScrollbarWidth, Shrinkable, Text, Wrap,
};
use warpui::fonts::{Properties, Weight};
use warpui::platform::Cursor;
use warpui::r#async::{SpawnedFutureHandle, Timer};
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{Coords, UiComponent, UiComponentStyles};
use warpui::{
    AppContext, Entity, EntityId, EventContext, FocusContext, SingletonEntity, TypedActionView,
    View, ViewContext, ViewHandle,
};

use super::model::{LocalCockpitModel, LocalCockpitModelEvent};
use crate::appearance::Appearance;
use crate::editor::{EditorView, Event as EditorEvent, SingleLineEditorOptions, TextOptions};
use crate::terminal::CLIAgent;
use crate::ui_components::buttons::icon_button_with_color;

const SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const ANIMATION_TICK_INTERVAL: Duration = Duration::from_millis(120);
const MAX_VISIBLE_SUBAGENTS_PER_CARD: usize = 6;

#[derive(Clone, Debug)]
pub enum LocalCockpitAction {
    SetFilter(CockpitFilter),
    ToggleGroupByProject,
    ToggleGroupCollapsed(String),
    ToggleLauncher,
    ToggleShowAllAgents,
    ToggleWorktreesCollapsed,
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
    new_agent: MouseStateHandle,
    next_blocked: MouseStateHandle,
    refresh: MouseStateHandle,
    config: MouseStateHandle,
    launch_worktree: MouseStateHandle,
    launch_here: MouseStateHandle,
}

pub struct LocalCockpitView {
    scroll_state: ClippedScrollStateHandle,
    filter: CockpitFilter,
    group_by_project: bool,
    collapsed_groups: HashSet<String>,
    launcher_expanded: Option<bool>,
    show_all_agents: bool,
    worktrees_collapsed: bool,
    anim_tick: u64,
    _anim_timer: Option<SpawnedFutureHandle>,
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
            LocalCockpitAction::ToggleGroupByProject => {
                self.group_by_project = !self.group_by_project;
                ctx.notify();
            }
            LocalCockpitAction::ToggleGroupCollapsed(key) => {
                if !self.collapsed_groups.remove(key) {
                    self.collapsed_groups.insert(key.clone());
                }
                ctx.notify();
            }
            LocalCockpitAction::ToggleLauncher => {
                let currently_open = self.is_launcher_open(ctx);
                self.launcher_expanded = Some(!currently_open);
                if !currently_open {
                    ctx.focus(&self.branch_editor);
                }
                ctx.notify();
            }
            LocalCockpitAction::ToggleShowAllAgents => {
                self.show_all_agents = !self.show_all_agents;
                ctx.notify();
            }
            LocalCockpitAction::ToggleWorktreesCollapsed => {
                self.worktrees_collapsed = !self.worktrees_collapsed;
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
                    self.launcher_expanded = Some(false);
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
                    self.launcher_expanded = Some(false);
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
            editor.set_placeholder_text("New branch name (optional)", ctx);
            editor
        });

        ctx.subscribe_to_view(&branch_editor, |me, _, event, ctx| {
            if matches!(event, EditorEvent::Enter) {
                me.handle_action(&LocalCockpitAction::LaunchInWorktree, ctx);
            }
        });

        ctx.subscribe_to_model(&LocalCockpitModel::handle(ctx), |me, _, event, ctx| {
            let LocalCockpitModelEvent::Changed = event;
            me.ensure_animation_loop(ctx);
            ctx.notify();
        });

        let mut view = Self {
            scroll_state: ClippedScrollStateHandle::default(),
            filter: CockpitFilter::All,
            group_by_project: true,
            collapsed_groups: HashSet::new(),
            launcher_expanded: None,
            show_all_agents: false,
            worktrees_collapsed: false,
            anim_tick: 0,
            _anim_timer: None,
            selected_agent_id,
            branch_editor,
            mouse_states: ButtonMouseStates::default(),
        };
        view.ensure_animation_loop(ctx);
        view
    }

    pub fn focus_branch_input(&mut self, ctx: &mut ViewContext<Self>) {
        self.launcher_expanded = Some(true);
        ctx.focus(&self.branch_editor);
        ctx.notify();
    }

    fn is_launcher_open(&self, app: &AppContext) -> bool {
        self.launcher_expanded
            .unwrap_or_else(|| LocalCockpitModel::as_ref(app).summary().total == 0)
    }

    fn ensure_animation_loop(&mut self, ctx: &mut ViewContext<Self>) {
        if !LocalCockpitModel::as_ref(ctx).has_active_animations() {
            self._anim_timer = None;
            return;
        }
        if self._anim_timer.is_some() {
            return;
        }
        self._anim_timer = Some(Self::schedule_animation_tick(ctx));
    }

    fn schedule_animation_tick(ctx: &mut ViewContext<Self>) -> SpawnedFutureHandle {
        ctx.spawn(
            async move {
                Timer::after(ANIMATION_TICK_INTERVAL).await;
            },
            |me, _, ctx| {
                if !LocalCockpitModel::as_ref(ctx).has_active_animations() {
                    me._anim_timer = None;
                    ctx.notify();
                    return;
                }
                me.anim_tick = me.anim_tick.wrapping_add(1);
                me._anim_timer = Some(Self::schedule_animation_tick(ctx));
                ctx.notify();
            },
        )
    }

    fn spinner_glyph(&self) -> &'static str {
        SPINNER_FRAMES[(self.anim_tick as usize) % SPINNER_FRAMES.len()]
    }

    fn pulse_alpha(&self, min_alpha: u8, max_alpha: u8) -> u8 {
        let phase = (self.anim_tick % 16) as f32;
        let ratio = if phase <= 8.0 {
            phase / 8.0
        } else {
            (16.0 - phase) / 8.0
        };
        let span = f32::from(max_alpha.saturating_sub(min_alpha));
        (f32::from(min_alpha) + span * ratio).round() as u8
    }

    fn render_header(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let summary = LocalCockpitModel::as_ref(app).summary();
        let sub_color = theme.sub_text_color(theme.background());
        let launcher_open = self.is_launcher_open(app);

        let mut left = Flex::row()
            .with_spacing(6.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(
                Text::new_inline("Agents", ui_font, 13.)
                    .with_color(theme.foreground().into_solid())
                    .with_style(Properties {
                        weight: Weight::Semibold,
                        ..Default::default()
                    })
                    .finish(),
            );

        if summary.needs_attention > 0 {
            left = left.with_child(render_soft_badge(
                &format!("▲ {}", summary.needs_attention),
                ColorU::new(251, 191, 36, 255),
                ColorU::new(245, 158, 11, self.pulse_alpha(32, 68)),
                ui_font,
            ));
        } else if summary.total > 0 {
            left = left.with_child(
                Text::new_inline(format!("{}", summary.total), ui_font, 11.)
                    .with_color(sub_color.into_solid())
                    .finish(),
            );
        }

        let new_agent_tooltip = appearance
            .ui_builder()
            .tool_tip("Launch new CLI agent".to_string())
            .build()
            .finish();
        let new_agent_btn = icon_button_with_color(
            appearance,
            Icon::Plus,
            launcher_open,
            self.mouse_states.new_agent.clone(),
            if launcher_open {
                theme.foreground()
            } else {
                sub_color
            },
        )
        .with_tooltip(move || new_agent_tooltip)
        .build()
        .on_click(|ctx, _, _| {
            ctx.dispatch_typed_action(LocalCockpitAction::ToggleLauncher);
        })
        .with_cursor(Cursor::PointingHand)
        .finish();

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
                ColorU::new(251, 191, 36, 255).into()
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
            .tool_tip("Edit ~/.config/cadence/cli_agents.toml".to_string())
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

        let right = Flex::row()
            .with_spacing(2.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(new_agent_btn)
            .with_child(next_blocked_btn)
            .with_child(refresh_btn)
            .with_child(config_btn)
            .finish();

        Container::new(
            Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(left.finish())
                .with_child(right)
                .finish(),
        )
        .with_padding_bottom(8.)
        .finish()
    }

    fn render_filter_row(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let summary = LocalCockpitModel::as_ref(app).summary();

        let filter_label = |name: &str, count: usize| {
            if count > 0 {
                format!("{name} {count}")
            } else {
                name.to_string()
            }
        };

        let filters = [
            (CockpitFilter::All, filter_label("All", summary.total)),
            (
                CockpitFilter::NeedsAttention,
                filter_label("Blocked", summary.needs_attention),
            ),
            (
                CockpitFilter::Working,
                filter_label("Active", summary.working),
            ),
            (CockpitFilter::Done, filter_label("Done", summary.done)),
        ];

        let mut tabs = Flex::row()
            .with_spacing(2.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min);

        for (filter, label) in filters {
            let active = self.filter == filter;
            let attention_tint =
                filter == CockpitFilter::NeedsAttention && summary.needs_attention > 0 && !active;
            tabs = tabs.with_child(render_filter_tab(
                appearance,
                &label,
                active,
                attention_tint,
                move |ctx| {
                    ctx.dispatch_typed_action(LocalCockpitAction::SetFilter(filter));
                },
            ));
        }

        let group_toggle_label = if self.group_by_project {
            "Grouped"
        } else {
            "Flat"
        };
        let group_toggle = render_ghost_text_button(
            appearance,
            group_toggle_label,
            false,
            |ctx| {
                ctx.dispatch_typed_action(LocalCockpitAction::ToggleGroupByProject);
            },
        );

        Container::new(
            Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(tabs.finish())
                .with_child(group_toggle)
                .finish(),
        )
        .with_padding_bottom(10.)
        .finish()
    }

    fn render_sessions_section(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let model = LocalCockpitModel::as_ref(app);

        let mut col = Flex::column()
            .with_spacing(8.)
            .with_main_axis_size(MainAxisSize::Min);

        if self.group_by_project {
            let groups = model.grouped_sessions(self.filter, "");
            if groups.is_empty() {
                col = col.with_child(render_empty_sessions_hint(theme, ui_font));
            } else {
                for group in groups {
                    col = col.with_child(self.render_project_group(&group, model, appearance));
                }
            }
        } else {
            let sessions = model.sorted_sessions(self.filter, "");
            if sessions.is_empty() {
                col = col.with_child(render_empty_sessions_hint(theme, ui_font));
            } else {
                for session in sessions {
                    let terminal_id = model.terminal_id_for_session(&session.id);
                    col = col.with_child(
                        self.render_session_card(session, terminal_id, true, appearance),
                    );
                }
            }
        }

        Container::new(col.finish()).with_padding_bottom(12.).finish()
    }

    fn render_project_group(
        &self,
        group: &CockpitProjectGroup<'_>,
        model: &LocalCockpitModel,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let is_collapsed = self.collapsed_groups.contains(&group.key);
        let chevron = if is_collapsed { "▸" } else { "▾" };
        let group_key = group.key.clone();
        let display_name = truncate_label(&group.display_name, 22);
        let count_label = format!("{}", group.sessions.len());
        let needs_attention = group.needs_attention;
        let active_subagents = group.active_subagents;
        let pulse_alpha = self.pulse_alpha(32, 68);
        let fg_color = theme.foreground().into_solid();
        let sub_color = theme.sub_text_color(theme.background()).into_solid();
        let hover_bg = internal_colors::fg_overlay_1(theme);

        let group_header = Hoverable::new(MouseStateHandle::default(), move |mouse_state| {
            let left = Flex::row()
                .with_spacing(5.)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_main_axis_size(MainAxisSize::Min)
                .with_child(
                    Text::new_inline(chevron.to_string(), ui_font, 10.)
                        .with_color(sub_color)
                        .finish(),
                )
                .with_child(
                    ConstrainedBox::new(
                        Icon::Folder
                            .to_warpui_icon(WarpThemeFill::Solid(sub_color))
                            .finish(),
                    )
                    .with_width(11.)
                    .with_height(11.)
                    .finish(),
                )
                .with_child(
                    Text::new_inline(display_name.clone(), ui_font, 11.)
                        .with_color(fg_color)
                        .with_style(Properties {
                            weight: Weight::Medium,
                            ..Default::default()
                        })
                        .finish(),
                )
                .with_child(
                    Text::new_inline(count_label.clone(), ui_font, 10.)
                        .with_color(sub_color)
                        .finish(),
                )
                .finish();

            let mut right = Flex::row()
                .with_spacing(4.)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_main_axis_size(MainAxisSize::Min);

            if needs_attention > 0 {
                right = right.with_child(render_soft_badge(
                    &format!("▲ {needs_attention}"),
                    ColorU::new(251, 191, 36, 255),
                    ColorU::new(245, 158, 11, pulse_alpha),
                    ui_font,
                ));
            }
            if active_subagents > 0 {
                right = right.with_child(render_soft_badge(
                    &format!("↳ {active_subagents}"),
                    ColorU::new(56, 189, 248, 255),
                    ColorU::new(14, 165, 233, 36),
                    ui_font,
                ));
            }

            let row = Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(left)
                .with_child(right.finish())
                .finish();

            let bg: Fill = if mouse_state.is_hovered() {
                hover_bg.into()
            } else {
                Fill::None
            };

            Container::new(row)
                .with_horizontal_padding(4.)
                .with_vertical_padding(3.)
                .with_background(bg)
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
                .finish()
        })
        .on_click(move |ctx, _, _| {
            ctx.dispatch_typed_action(LocalCockpitAction::ToggleGroupCollapsed(group_key.clone()));
        })
        .with_cursor(Cursor::PointingHand)
        .finish();

        let mut group_col = Flex::column()
            .with_spacing(4.)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(group_header);

        if !is_collapsed {
            let mut cards = Flex::column()
                .with_spacing(5.)
                .with_main_axis_size(MainAxisSize::Min);
            for session in &group.sessions {
                let terminal_id = model.terminal_id_for_session(&session.id);
                cards = cards.with_child(
                    self.render_session_card(session, terminal_id, false, appearance),
                );
            }
            group_col = group_col.with_child(cards.finish());
        }

        group_col.finish()
    }

    fn render_session_card(
        &self,
        session: &CockpitSession,
        terminal_id: Option<EntityId>,
        show_repo_name: bool,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let fg_color = theme.foreground().into_solid();
        let sub_color = theme.sub_text_color(theme.background()).into_solid();
        let card_bg = internal_colors::fg_overlay_1(theme);
        let card_hover_bg = internal_colors::fg_overlay_2(theme);
        let border_fill: Fill = if session.status.needs_attention() {
            ColorU::new(245, 158, 11, self.pulse_alpha(90, 200)).into()
        } else {
            internal_colors::fg_overlay_2(theme).into()
        };

        // Primary headline: task summary/prompt first, falling back to agent name.
        let primary_title = match &session.status {
            CockpitSessionStatus::Blocked { message, .. }
            | CockpitSessionStatus::Failed { message } => message
                .as_deref()
                .or(session.summary.as_deref())
                .or(session.tool_name.as_deref()),
            _ => session.summary.as_deref().or(session.tool_name.as_deref()),
        }
        .map(|s| truncate_label(s, 36))
        .unwrap_or_else(|| session.agent_name.clone());

        let mut meta_parts = vec![session.agent_name.clone()];
        if show_repo_name && let Some(repo) = session.repo_name.as_deref() {
            meta_parts.push(repo.to_string());
        }
        if let Some(branch) = session.branch.as_deref() {
            let prefix = if session.is_worktree { "WT:" } else { "" };
            meta_parts.push(format!("{prefix}{branch}"));
        }
        if session.dirty_files > 0 {
            meta_parts.push(format!("{} dirty", session.dirty_files));
        }
        let meta_line = meta_parts.join(" · ");

        let agent_id_clone = session.agent_id.clone();
        let status_clone = session.status.clone();
        let spinner = self.spinner_glyph();
        let pulse_alpha = self.pulse_alpha(32, 72);

        // Top clickable area focuses the terminal session directly.
        let header_and_title = Hoverable::new(MouseStateHandle::default(), move |mouse_state| {
            let avatar = render_agent_avatar(&agent_id_clone, theme);
            let status_el = render_session_status_indicator(
                &status_clone,
                spinner,
                pulse_alpha,
                ui_font,
                sub_color,
            );

            let top_row = Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_spacing(6.)
                .with_child(
                    Shrinkable::new(
                        1.,
                        Flex::row()
                            .with_spacing(7.)
                            .with_cross_axis_alignment(CrossAxisAlignment::Center)
                            .with_main_axis_size(MainAxisSize::Min)
                            .with_child(avatar)
                            .with_child(
                                Shrinkable::new(
                                    1.,
                                    Text::new_inline(primary_title.clone(), ui_font, 12.)
                                        .with_color(fg_color)
                                        .with_style(Properties {
                                            weight: Weight::Medium,
                                            ..Default::default()
                                        })
                                        .finish(),
                                )
                                .finish(),
                            )
                            .finish(),
                    )
                    .finish(),
                )
                .with_child(status_el)
                .finish();

            let bg: Fill = if mouse_state.is_hovered() {
                card_hover_bg.into()
            } else {
                Fill::None
            };
            Container::new(top_row)
                .with_horizontal_padding(4.)
                .with_vertical_padding(2.)
                .with_background(bg)
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
                .finish()
        });

        let top_clickable: Box<dyn Element> = if let Some(tid) = terminal_id {
            header_and_title
                .on_click(move |ctx, _, _| {
                    ctx.dispatch_typed_action(LocalCockpitAction::FocusSession(tid));
                })
                .with_cursor(Cursor::PointingHand)
                .finish()
        } else {
            header_and_title.finish()
        };

        // Second row: subtle metadata on the left, clean ghost actions on the right.
        let mut inline_actions = Flex::row()
            .with_spacing(2.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min);

        if let Some(cwd) = session.cwd.clone() {
            inline_actions = inline_actions.with_child(render_ghost_text_button(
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
            inline_actions = inline_actions.with_child(render_ghost_text_button(
                appearance,
                "Stop",
                true,
                move |ctx| {
                    ctx.dispatch_typed_action(LocalCockpitAction::InterruptSession(tid));
                },
            ));
        }

        let meta_row = Container::new(
            Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_spacing(6.)
                .with_child(
                    Shrinkable::new(
                        1.,
                        Text::new_inline(truncate_label(&meta_line, 34), ui_font, 10.5)
                            .with_color(sub_color)
                            .finish(),
                    )
                    .finish(),
                )
                .with_child(inline_actions.finish())
                .finish(),
        )
        .with_padding_left(29.)
        .with_padding_right(2.)
        .finish();

        let mut card_col = Flex::column()
            .with_spacing(3.)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(top_clickable)
            .with_child(meta_row);

        if !session.subagents.is_empty() {
            card_col = card_col.with_child(self.render_subagents_tree(
                &session.subagents,
                appearance,
            ));
        }

        Container::new(card_col.finish())
            .with_horizontal_padding(6.)
            .with_vertical_padding(6.)
            .with_background(card_bg)
            .with_border(Border::all(1.).with_border_fill(border_fill))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(7.)))
            .finish()
    }

    fn render_subagents_tree(
        &self,
        subagents: &[SubagentInfo],
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let sub_color = theme.sub_text_color(theme.background()).into_solid();

        let mut tree = Flex::column()
            .with_spacing(2.5)
            .with_main_axis_size(MainAxisSize::Min);

        let visible_count = subagents.len().min(MAX_VISIBLE_SUBAGENTS_PER_CARD);
        for (idx, sub) in subagents.iter().take(visible_count).enumerate() {
            let is_last = idx + 1 == visible_count && subagents.len() <= visible_count;
            let branch_glyph = if is_last { "└─" } else { "├─" };
            let (status_glyph, status_color) = match &sub.status {
                CockpitSessionStatus::Working => (
                    self.spinner_glyph(),
                    ColorU::new(56, 189, 248, self.pulse_alpha(175, 255)),
                ),
                CockpitSessionStatus::Blocked { .. } => {
                    ("▲", ColorU::new(251, 191, 36, self.pulse_alpha(175, 255)))
                }
                CockpitSessionStatus::Failed { .. } => ("✕", ColorU::new(248, 113, 113, 255)),
                CockpitSessionStatus::Done => ("✓", ColorU::new(74, 222, 128, 220)),
                CockpitSessionStatus::Cancelled | CockpitSessionStatus::Idle => ("○", sub_color),
            };

            let indent_px = f32::from(sub.depth.saturating_sub(1).min(3)) * 8.;
            let mut row = Flex::row()
                .with_spacing(4.)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_main_axis_size(MainAxisSize::Max)
                .with_child(
                    Text::new_inline(branch_glyph.to_string(), ui_font, 9.5)
                        .with_color(sub_color)
                        .finish(),
                )
                .with_child(
                    Text::new_inline(status_glyph.to_string(), ui_font, 10.)
                        .with_color(status_color)
                        .with_style(Properties {
                            weight: Weight::Semibold,
                            ..Default::default()
                        })
                        .finish(),
                )
                .with_child(
                    Text::new_inline(truncate_label(&sub.name, 16), ui_font, 10.)
                        .with_color(theme.foreground().into_solid())
                        .with_style(Properties {
                            weight: Weight::Medium,
                            ..Default::default()
                        })
                        .finish(),
                );

            if let Some(title) = sub.title.as_deref() {
                row = row.with_child(
                    Shrinkable::new(
                        1.,
                        Text::new_inline(truncate_label(title, 30), ui_font, 10.)
                            .with_color(sub_color)
                            .finish(),
                    )
                    .finish(),
                );
            }

            let row_el: Box<dyn Element> = if indent_px > 0. {
                Container::new(row.finish())
                    .with_padding_left(indent_px)
                    .finish()
            } else {
                row.finish()
            };
            tree = tree.with_child(row_el);
        }

        if subagents.len() > visible_count {
            let remaining = subagents.len() - visible_count;
            tree = tree.with_child(
                Text::new_inline(format!("└─ +{remaining} more"), ui_font, 9.5)
                    .with_color(sub_color)
                    .finish(),
            );
        }

        Container::new(tree.finish())
            .with_padding_left(14.)
            .with_padding_top(3.)
            .with_padding_bottom(1.)
            .finish()
    }

    fn render_launcher_section(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let model = LocalCockpitModel::as_ref(app);
        let is_open = self.is_launcher_open(app);

        let header = render_collapsible_section_header(
            appearance,
            "Launch Agent",
            None,
            is_open,
            |ctx| {
                ctx.dispatch_typed_action(LocalCockpitAction::ToggleLauncher);
            },
        );

        let mut col = Flex::column()
            .with_spacing(6.)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(header);

        if is_open {
            let installed = model.installed_agents();
            let agents_to_show: Vec<_> = if self.show_all_agents || installed.is_empty() {
                model.ordered_agents()
            } else {
                installed.clone()
            };

            let mut agent_chips = Wrap::row().with_spacing(4.);
            for agent in &agents_to_show {
                let is_selected = self.selected_agent_id == agent.id;
                let agent_id = agent.id.clone();
                agent_chips = agent_chips.with_child(render_agent_choice_chip(
                    appearance,
                    &agent.display_name,
                    agent.installed,
                    is_selected,
                    move |ctx| {
                        ctx.dispatch_typed_action(LocalCockpitAction::SelectAgent(
                            agent_id.clone(),
                        ));
                    },
                ));
            }

            if !installed.is_empty() && model.all_agents().len() > installed.len() {
                let toggle_label = if self.show_all_agents {
                    "Installed"
                } else {
                    "All…"
                };
                agent_chips = agent_chips.with_child(render_ghost_text_button(
                    appearance,
                    toggle_label,
                    false,
                    |ctx| {
                        ctx.dispatch_typed_action(LocalCockpitAction::ToggleShowAllAgents);
                    },
                ));
            }

            let branch_input = Container::new(
                ConstrainedBox::new(ChildView::new(&self.branch_editor).finish())
                    .with_min_height(24.)
                    .finish(),
            )
            .with_horizontal_padding(8.)
            .with_vertical_padding(3.)
            .with_background(internal_colors::fg_overlay_1(theme))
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
                    "New Worktree".to_string()
                } else {
                    "New Tab".to_string()
                })
                .with_style(UiComponentStyles {
                    font_size: Some(11.),
                    padding: Some(Coords::default().top(4.5).bottom(4.5).left(10.).right(10.)),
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
                    font_size: Some(11.),
                    padding: Some(Coords::default().top(4.5).bottom(4.5).left(8.).right(8.)),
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
                .with_spacing(7.)
                .with_main_axis_size(MainAxisSize::Min)
                .with_child(agent_chips.finish())
                .with_child(branch_input)
                .with_child(launch_buttons)
                .finish();

            col = col.with_child(
                Container::new(inner)
                    .with_uniform_padding(8.)
                    .with_background(internal_colors::fg_overlay_1(theme))
                    .with_border(
                        Border::all(1.).with_border_fill(internal_colors::fg_overlay_2(theme)),
                    )
                    .with_corner_radius(CornerRadius::with_all(Radius::Pixels(7.)))
                    .finish(),
            );
        }

        Container::new(col.finish()).with_padding_bottom(10.).finish()
    }

    fn render_worktrees_section(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let model = LocalCockpitModel::as_ref(app);

        let repo_label = model
            .active_repo_root()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string());
        let wt_count = model.active_worktrees().len();

        let subtitle = match (repo_label, model.is_refreshing_worktrees()) {
            (Some(repo), true) => Some(format!("{repo} · syncing…")),
            (Some(repo), false) => Some(format!("{repo} · {wt_count}")),
            (None, _) => None,
        };

        let header = render_collapsible_section_header(
            appearance,
            "Worktrees",
            subtitle.as_deref(),
            !self.worktrees_collapsed,
            |ctx| {
                ctx.dispatch_typed_action(LocalCockpitAction::ToggleWorktreesCollapsed);
            },
        );

        let mut col = Flex::column()
            .with_spacing(5.)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(header);

        if !self.worktrees_collapsed {
            if let Some(err) = model.worktree_error() {
                col = col.with_child(
                    Text::new(truncate_label(err, 90), ui_font, 10.5)
                        .with_color(ColorU::new(248, 113, 113, 255))
                        .finish(),
                );
            }

            if model.active_worktrees().is_empty() {
                col = col.with_child(
                    Container::new(
                        Text::new(
                            "Open a Git repository in any tab to manage parallel worktrees.",
                            ui_font,
                            10.5,
                        )
                        .with_color(theme.sub_text_color(theme.background()).into_solid())
                        .finish(),
                    )
                    .with_horizontal_padding(4.)
                    .finish(),
                );
            } else {
                for wt in model.active_worktrees() {
                    col = col.with_child(render_worktree_row(wt, appearance));
                }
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
        if focus_ctx.is_self_focused() && self.is_launcher_open(ctx) {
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
                .with_child(render_subtle_divider(theme))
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

fn agent_id_to_cli_agent(agent_id: &str) -> Option<CLIAgent> {
    match agent_id.to_ascii_lowercase().as_str() {
        "claude" => Some(CLIAgent::Claude),
        "codex" => Some(CLIAgent::Codex),
        "agy" | "antigravity" => Some(CLIAgent::Antigravity),
        "gemini" => Some(CLIAgent::Gemini),
        "opencode" => Some(CLIAgent::OpenCode),
        "cursor-agent" | "cursor" => Some(CLIAgent::CursorCli),
        "copilot" => Some(CLIAgent::Copilot),
        "goose" => Some(CLIAgent::Goose),
        "amp" => Some(CLIAgent::Amp),
        "droid" => Some(CLIAgent::Droid),
        "pi" => Some(CLIAgent::Pi),
        _ => None,
    }
}

fn render_agent_avatar(
    agent_id: &str,
    theme: &warp_core::ui::theme::WarpTheme,
) -> Box<dyn Element> {
    if let Some(cli_agent) = agent_id_to_cli_agent(agent_id)
        && let Some(icon) = cli_agent.icon()
    {
        let bg = cli_agent
            .brand_color()
            .unwrap_or_else(|| internal_colors::fg_overlay_3(theme).into_solid());
        let icon_fg = cli_agent.brand_icon_color();
        return Container::new(
            ConstrainedBox::new(icon.to_warpui_icon(WarpThemeFill::Solid(icon_fg)).finish())
                .with_width(11.)
                .with_height(11.)
                .finish(),
        )
        .with_uniform_padding(3.5)
        .with_background(bg)
        .with_corner_radius(CornerRadius::with_all(Radius::Percentage(50.)))
        .finish();
    }

    let sub = theme.sub_text_color(theme.background()).into_solid();
    Container::new(
        ConstrainedBox::new(Icon::Terminal.to_warpui_icon(WarpThemeFill::Solid(sub)).finish())
            .with_width(11.)
            .with_height(11.)
            .finish(),
    )
    .with_uniform_padding(3.5)
    .with_background(internal_colors::fg_overlay_2(theme))
    .with_corner_radius(CornerRadius::with_all(Radius::Percentage(50.)))
    .finish()
}

fn render_session_status_indicator(
    status: &CockpitSessionStatus,
    spinner: &str,
    pulse_alpha: u8,
    font_family: warpui::fonts::FamilyId,
    sub_color: ColorU,
) -> Box<dyn Element> {
    match status {
        CockpitSessionStatus::Working => render_soft_badge(
            &format!("{spinner} Running"),
            ColorU::new(52, 211, 153, 255),
            ColorU::new(16, 185, 129, 34),
            font_family,
        ),
        CockpitSessionStatus::Blocked { reason, .. } => {
            let label = match reason {
                BlockedReason::PermissionRequest => "▲ Approval",
                BlockedReason::QuestionAsked => "▲ Question",
                BlockedReason::NeedsInput => "▲ Input",
            };
            render_soft_badge(
                label,
                ColorU::new(251, 191, 36, 255),
                ColorU::new(245, 158, 11, pulse_alpha),
                font_family,
            )
        }
        CockpitSessionStatus::Failed { .. } => render_soft_badge(
            "✕ Failed",
            ColorU::new(248, 113, 113, 255),
            ColorU::new(239, 68, 68, 38),
            font_family,
        ),
        CockpitSessionStatus::Done => Text::new_inline("✓".to_string(), font_family, 11.5)
            .with_color(ColorU::new(74, 222, 128, 220))
            .with_style(Properties {
                weight: Weight::Semibold,
                ..Default::default()
            })
            .finish(),
        CockpitSessionStatus::Cancelled | CockpitSessionStatus::Idle => {
            Text::new_inline("○".to_string(), font_family, 10.5)
                .with_color(sub_color)
                .finish()
        }
    }
}

fn render_worktree_row(wt: &WorktreeInfo, appearance: &Appearance) -> Box<dyn Element> {
    let theme = appearance.theme();
    let ui_font = appearance.ui_font_family();
    let fg = theme.foreground().into_solid();
    let sub = theme.sub_text_color(theme.background()).into_solid();

    let branch_label = wt.display_branch();
    let dirty = wt.dirty_files();
    let mut stats = Vec::new();
    let sha = wt.short_sha();
    if !sha.is_empty() {
        stats.push(sha.to_string());
    }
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

    let mut left_top = Flex::row()
        .with_spacing(5.)
        .with_cross_axis_alignment(CrossAxisAlignment::Center)
        .with_main_axis_size(MainAxisSize::Min)
        .with_child(
            ConstrainedBox::new(Icon::GitBranch.to_warpui_icon(WarpThemeFill::Solid(sub)).finish())
                .with_width(11.)
                .with_height(11.)
                .finish(),
        )
        .with_child(
            Text::new_inline(truncate_label(branch_label, 22), ui_font, 11.5)
                .with_color(fg)
                .with_style(Properties {
                    weight: Weight::Medium,
                    ..Default::default()
                })
                .finish(),
        );

    if wt.is_main {
        left_top = left_top.with_child(render_soft_badge(
            "main",
            sub,
            internal_colors::fg_overlay_2(theme).into_solid(),
            ui_font,
        ));
    }

    let top = Flex::row()
        .with_main_axis_size(MainAxisSize::Max)
        .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
        .with_cross_axis_alignment(CrossAxisAlignment::Center)
        .with_child(left_top.finish())
        .with_child(
            Text::new_inline(stats.join(" · "), ui_font, 10.)
                .with_color(sub)
                .finish(),
        )
        .finish();

    let mut actions = Flex::row()
        .with_spacing(2.)
        .with_cross_axis_alignment(CrossAxisAlignment::Center)
        .with_main_axis_size(MainAxisSize::Min);
    actions = actions.with_child(render_ghost_text_button(
        appearance,
        "Tab",
        false,
        move |ctx| {
            ctx.dispatch_typed_action(LocalCockpitAction::OpenWorktreeTab(path_for_tab.clone()));
        },
    ));
    actions = actions.with_child(render_ghost_text_button(
        appearance,
        "+ Agent",
        false,
        move |ctx| {
            ctx.dispatch_typed_action(LocalCockpitAction::LaunchInExistingWorktree(
                path_for_agent.clone(),
            ));
        },
    ));
    actions = actions.with_child(render_ghost_text_button(
        appearance,
        "Diff",
        false,
        move |ctx| {
            ctx.dispatch_typed_action(LocalCockpitAction::OpenDiff {
                path: path_for_diff.clone(),
                terminal_view_id: None,
            });
        },
    ));
    if !wt.is_main {
        actions = actions.with_child(render_ghost_text_button(
            appearance,
            "Remove",
            true,
            move |ctx| {
                ctx.dispatch_typed_action(LocalCockpitAction::RemoveWorktree(path_for_rm.clone()));
            },
        ));
    }

    let col = Flex::column()
        .with_spacing(3.)
        .with_main_axis_size(MainAxisSize::Min)
        .with_child(top)
        .with_child(
            Container::new(actions.finish())
                .with_padding_left(14.)
                .finish(),
        )
        .finish();

    Container::new(col)
        .with_horizontal_padding(7.)
        .with_vertical_padding(6.)
        .with_background(internal_colors::fg_overlay_1(theme))
        .with_border(Border::all(1.).with_border_fill(internal_colors::fg_overlay_2(theme)))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
        .finish()
}

fn render_collapsible_section_header(
    appearance: &Appearance,
    title: &str,
    subtitle: Option<&str>,
    expanded: bool,
    on_click: impl Fn(&mut EventContext) + 'static,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let ui_font = appearance.ui_font_family();
    let sub_color = theme.sub_text_color(theme.background()).into_solid();
    let fg_color = theme.foreground().into_solid();
    let hover_bg = internal_colors::fg_overlay_1(theme);
    let chevron = if expanded { "▾" } else { "▸" };
    let title = title.to_string();
    let subtitle = subtitle.map(str::to_string);

    Hoverable::new(MouseStateHandle::default(), move |mouse_state| {
        let mut row = Flex::row()
            .with_spacing(5.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Max)
            .with_child(
                Text::new_inline(chevron.to_string(), ui_font, 10.)
                    .with_color(sub_color)
                    .finish(),
            )
            .with_child(
                Text::new_inline(title.clone(), ui_font, 11.)
                    .with_color(if mouse_state.is_hovered() {
                        fg_color
                    } else {
                        sub_color
                    })
                    .with_style(Properties {
                        weight: Weight::Semibold,
                        ..Default::default()
                    })
                    .finish(),
            );

        if let Some(sub) = &subtitle {
            row = row.with_child(
                Text::new_inline(sub.clone(), ui_font, 10.)
                    .with_color(sub_color)
                    .finish(),
            );
        }

        let bg: Fill = if mouse_state.is_hovered() {
            hover_bg.into()
        } else {
            Fill::None
        };

        Container::new(row.finish())
            .with_horizontal_padding(4.)
            .with_vertical_padding(3.5)
            .with_background(bg)
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
            .finish()
    })
    .on_click(move |ctx, _, _| on_click(ctx))
    .with_cursor(Cursor::PointingHand)
    .finish()
}

fn render_subtle_divider(theme: &warp_core::ui::theme::WarpTheme) -> Box<dyn Element> {
    Container::new(
        ConstrainedBox::new(Empty::new().finish())
            .with_height(1.)
            .finish(),
    )
    .with_background(internal_colors::fg_overlay_2(theme))
    .with_margin_bottom(10.)
    .finish()
}

fn render_soft_badge(
    text: &str,
    fg: ColorU,
    bg: ColorU,
    font_family: warpui::fonts::FamilyId,
) -> Box<dyn Element> {
    Container::new(
        Text::new_inline(text.to_string(), font_family, 9.5)
            .with_color(fg)
            .with_style(Properties {
                weight: Weight::Medium,
                ..Default::default()
            })
            .finish(),
    )
    .with_horizontal_padding(6.)
    .with_vertical_padding(2.)
    .with_background(bg)
    .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
    .finish()
}

fn render_filter_tab(
    appearance: &Appearance,
    label: &str,
    active: bool,
    attention_tint: bool,
    on_click: impl Fn(&mut EventContext) + 'static,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let ui_font = appearance.ui_font_family();
    let active_bg = internal_colors::fg_overlay_3(theme);
    let hover_bg = internal_colors::fg_overlay_1(theme);
    let fg = if active {
        theme.foreground().into_solid()
    } else if attention_tint {
        ColorU::new(251, 191, 36, 255)
    } else {
        theme.sub_text_color(theme.background()).into_solid()
    };
    let hover_fg = theme.foreground().into_solid();
    let label = label.to_string();

    Hoverable::new(MouseStateHandle::default(), move |mouse_state| {
        let bg: Fill = if active {
            active_bg.into()
        } else if mouse_state.is_hovered() {
            hover_bg.into()
        } else {
            Fill::None
        };
        let text_color = if active || mouse_state.is_hovered() {
            hover_fg
        } else {
            fg
        };

        Container::new(
            Text::new_inline(label.clone(), ui_font, 10.5)
                .with_color(text_color)
                .with_style(Properties {
                    weight: if active {
                        Weight::Medium
                    } else {
                        Weight::Normal
                    },
                    ..Default::default()
                })
                .finish(),
        )
        .with_horizontal_padding(6.)
        .with_vertical_padding(3.)
        .with_background(bg)
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
        .finish()
    })
    .on_click(move |ctx, _, _| on_click(ctx))
    .with_cursor(Cursor::PointingHand)
    .finish()
}

fn render_agent_choice_chip(
    appearance: &Appearance,
    label: &str,
    installed: bool,
    selected: bool,
    on_click: impl Fn(&mut EventContext) + 'static,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let ui_font = appearance.ui_font_family();
    let fg_active = theme.foreground().into_solid();
    let fg_muted = theme.sub_text_color(theme.background()).into_solid();
    let selected_bg = internal_colors::fg_overlay_3(theme);
    let idle_bg = internal_colors::fg_overlay_2(theme);
    let accent_border: Fill = theme.accent().into();
    let subtle_border: Fill = internal_colors::fg_overlay_3(theme).into();
    let label = label.to_string();

    Hoverable::new(MouseStateHandle::default(), move |mouse_state| {
        let dot_color = if installed {
            ColorU::new(52, 211, 153, 220)
        } else {
            ColorU::new(107, 114, 128, 160)
        };
        let dot = Container::new(
            ConstrainedBox::new(Empty::new().finish())
                .with_width(5.)
                .with_height(5.)
                .finish(),
        )
        .with_background(dot_color)
        .with_corner_radius(CornerRadius::with_all(Radius::Percentage(50.)))
        .finish();

        let content = Flex::row()
            .with_spacing(5.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(dot)
            .with_child(
                Text::new_inline(label.clone(), ui_font, 10.5)
                    .with_color(if selected || mouse_state.is_hovered() {
                        fg_active
                    } else {
                        fg_muted
                    })
                    .with_style(Properties {
                        weight: if selected {
                            Weight::Medium
                        } else {
                            Weight::Normal
                        },
                        ..Default::default()
                    })
                    .finish(),
            )
            .finish();

        Container::new(content)
            .with_horizontal_padding(7.)
            .with_vertical_padding(3.5)
            .with_background(if selected || mouse_state.is_hovered() {
                selected_bg
            } else {
                idle_bg
            })
            .with_border(Border::all(1.).with_border_fill(if selected {
                accent_border
            } else {
                subtle_border
            }))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(5.)))
            .finish()
    })
    .on_click(move |ctx, _, _| on_click(ctx))
    .with_cursor(Cursor::PointingHand)
    .finish()
}

fn render_ghost_text_button(
    appearance: &Appearance,
    label: &str,
    danger: bool,
    on_click: impl Fn(&mut EventContext) + 'static,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let ui_font = appearance.ui_font_family();
    let fg_idle = if danger {
        ColorU::new(248, 113, 113, 200)
    } else {
        theme.sub_text_color(theme.background()).into_solid()
    };
    let fg_hover = if danger {
        ColorU::new(248, 113, 113, 255)
    } else {
        theme.foreground().into_solid()
    };
    let hover_bg = if danger {
        ColorU::new(239, 68, 68, 32).into()
    } else {
        internal_colors::fg_overlay_2(theme)
    };
    let label = label.to_string();

    Hoverable::new(MouseStateHandle::default(), move |mouse_state| {
        let hovered = mouse_state.is_hovered();
        let bg: Fill = if hovered {
            hover_bg.into()
        } else {
            Fill::None
        };
        Container::new(
            Text::new_inline(label.clone(), ui_font, 10.)
                .with_color(if hovered { fg_hover } else { fg_idle })
                .with_style(Properties {
                    weight: Weight::Medium,
                    ..Default::default()
                })
                .finish(),
        )
        .with_horizontal_padding(5.)
        .with_vertical_padding(2.)
        .with_background(bg)
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
        .finish()
    })
    .on_click(move |ctx, _, _| on_click(ctx))
    .with_cursor(Cursor::PointingHand)
    .finish()
}

fn render_empty_sessions_hint(
    theme: &warp_core::ui::theme::WarpTheme,
    ui_font: warpui::fonts::FamilyId,
) -> Box<dyn Element> {
    Container::new(
        Text::new(
            "No active sessions.\nRun claude, codex, or agy in any tab, or launch one below.",
            ui_font,
            11.,
        )
        .with_color(theme.sub_text_color(theme.background()).into_solid())
        .finish(),
    )
    .with_uniform_padding(10.)
    .with_background(internal_colors::fg_overlay_1(theme))
    .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
    .finish()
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
