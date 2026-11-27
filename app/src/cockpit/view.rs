use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use local_agent_cockpit::{
    BlockedReason, CockpitFilter, CockpitProjectGroup, CockpitSession, CockpitSessionStatus,
    SubagentInfo, WorktreeInfo,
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
use crate::ui_components::buttons::icon_button_with_color;

const SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const ANIMATION_TICK_INTERVAL: Duration = Duration::from_millis(120);
const MAX_VISIBLE_SUBAGENTS_PER_CARD: usize = 6;

#[derive(Clone, Debug)]
pub enum LocalCockpitAction {
    SetFilter(CockpitFilter),
    ToggleGroupByProject,
    ToggleGroupCollapsed(String),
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
    group_by_project: bool,
    collapsed_groups: HashSet<String>,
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
            anim_tick: 0,
            _anim_timer: None,
            selected_agent_id,
            branch_editor,
            mouse_states: ButtonMouseStates::default(),
        };
        view.ensure_animation_loop(ctx);
        view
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
        // 16-tick (~1.9s) smooth triangular breathing wave.
        let phase = (self.anim_tick % 16) as f32;
        let ratio = if phase <= 8.0 {
            phase / 8.0
        } else {
            (16.0 - phase) / 8.0
        };
        let span = f32::from(max_alpha.saturating_sub(min_alpha));
        (f32::from(min_alpha) + span * ratio).round() as u8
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
                ColorU::new(217, 119, 6, self.pulse_alpha(185, 255)),
                ui_font,
            ));
        }
        if summary.working > 0 {
            badges = badges.with_child(render_pill(
                &format!("{} {}", self.spinner_glyph(), summary.working),
                ColorU::new(255, 255, 255, 255),
                ColorU::new(16, 185, 129, 255),
                ui_font,
            ));
        }
        if summary.active_subagents > 0 {
            badges = badges.with_child(render_pill(
                &format!("↳ {}", summary.active_subagents),
                ColorU::new(255, 255, 255, 255),
                ColorU::new(14, 165, 233, 235),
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

        let group_label = if self.group_by_project {
            "By Project"
        } else {
            "Flat"
        };
        row = row.with_child(render_chip_button(
            appearance,
            group_label,
            self.group_by_project,
            |ctx| {
                ctx.dispatch_typed_action(LocalCockpitAction::ToggleGroupByProject);
            },
        ));

        Container::new(row.finish()).with_padding_bottom(10.).finish()
    }

    fn render_sessions_section(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let model = LocalCockpitModel::as_ref(app);

        let mut col = Flex::column()
            .with_spacing(6.)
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
        let count_label = format!("({})", group.sessions.len());
        let parent_hint = group
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .map(|s| truncate_label(&s, 14));
        let needs_attention = group.needs_attention;
        let working = group.working;
        let active_subagents = group.active_subagents;
        let spinner = self.spinner_glyph();
        let pulse_alpha = self.pulse_alpha(180, 255);
        let fg_color = theme.foreground().into_solid();
        let sub_color = theme.sub_text_color(theme.background()).into_solid();
        let header_bg = internal_colors::fg_overlay_2(theme);
        let header_hover_bg = internal_colors::fg_overlay_3(theme);

        let group_header = Hoverable::new(MouseStateHandle::default(), move |mouse_state| {
            let mut left = Flex::row()
                .with_spacing(5.)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_main_axis_size(MainAxisSize::Min)
                .with_child(
                    Text::new_inline(chevron.to_string(), ui_font, 10.5)
                        .with_color(sub_color)
                        .finish(),
                )
                .with_child(
                    Text::new_inline(display_name.clone(), ui_font, 11.5)
                        .with_color(fg_color)
                        .with_style(Properties {
                            weight: Weight::Semibold,
                            ..Default::default()
                        })
                        .finish(),
                )
                .with_child(
                    Text::new_inline(count_label.clone(), ui_font, 10.5)
                        .with_color(sub_color)
                        .finish(),
                );

            if let Some(parent_name) = &parent_hint {
                left = left.with_child(
                    Text::new_inline(parent_name.clone(), ui_font, 9.5)
                        .with_color(sub_color)
                        .finish(),
                );
            }

            let mut group_badges = Flex::row()
                .with_spacing(4.)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_main_axis_size(MainAxisSize::Min);

            if needs_attention > 0 {
                group_badges = group_badges.with_child(render_pill(
                    &format!("▲ {needs_attention}"),
                    ColorU::new(255, 255, 255, 255),
                    ColorU::new(217, 119, 6, pulse_alpha),
                    ui_font,
                ));
            }
            if working > 0 {
                group_badges = group_badges.with_child(render_pill(
                    &format!("{spinner} {working}"),
                    ColorU::new(255, 255, 255, 255),
                    ColorU::new(16, 185, 129, 255),
                    ui_font,
                ));
            }
            if active_subagents > 0 {
                group_badges = group_badges.with_child(render_pill(
                    &format!("↳ {active_subagents}"),
                    ColorU::new(255, 255, 255, 255),
                    ColorU::new(14, 165, 233, 235),
                    ui_font,
                ));
            }

            let header_content = Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(left.finish())
                .with_child(group_badges.finish())
                .finish();

            let bg = if mouse_state.is_hovered() {
                header_hover_bg
            } else {
                header_bg
            };

            Container::new(header_content)
                .with_horizontal_padding(7.)
                .with_vertical_padding(4.5)
                .with_background(bg)
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(5.)))
                .finish()
        })
        .on_click(move |ctx, _, _| {
            ctx.dispatch_typed_action(LocalCockpitAction::ToggleGroupCollapsed(group_key.clone()));
        })
        .with_cursor(Cursor::PointingHand)
        .finish();

        let mut group_col = Flex::column()
            .with_spacing(5.)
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
            group_col = group_col.with_child(
                Container::new(cards.finish())
                    .with_padding_left(6.)
                    .finish(),
            );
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
        let (badge_label, badge_bg) = self.animated_status_badge(&session.status);

        let border_fill: Fill = if session.status.needs_attention() {
            ColorU::new(245, 158, 11, self.pulse_alpha(120, 245)).into()
        } else if session.status.is_working() {
            ColorU::new(16, 185, 129, self.pulse_alpha(95, 190)).into()
        } else {
            internal_colors::fg_overlay_3(theme).into()
        };

        let status_dot_color = match &session.status {
            CockpitSessionStatus::Working => ColorU::new(16, 185, 129, self.pulse_alpha(135, 255)),
            CockpitSessionStatus::Blocked { .. } => {
                ColorU::new(245, 158, 11, self.pulse_alpha(135, 255))
            }
            CockpitSessionStatus::Failed { .. } => ColorU::new(239, 68, 68, 255),
            CockpitSessionStatus::Done => ColorU::new(59, 130, 246, 220),
            CockpitSessionStatus::Cancelled | CockpitSessionStatus::Idle => {
                ColorU::new(107, 114, 128, 200)
            }
        };

        let status_dot = Container::new(
            ConstrainedBox::new(warpui::elements::Empty::new().finish())
                .with_width(6.)
                .with_height(6.)
                .finish(),
        )
        .with_background(status_dot_color)
        .with_corner_radius(CornerRadius::with_all(Radius::Percentage(50.)))
        .finish();

        let title_row = Flex::row()
            .with_spacing(6.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(status_dot)
            .with_child(
                Text::new_inline(session.agent_name.clone(), ui_font, 12.)
                    .with_color(theme.foreground().into_solid())
                    .with_style(Properties {
                        weight: Weight::Semibold,
                        ..Default::default()
                    })
                    .finish(),
            )
            .finish();

        let header = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(title_row)
            .with_child(render_pill(
                &badge_label,
                ColorU::new(255, 255, 255, 255),
                badge_bg,
                ui_font,
            ))
            .finish();

        let mut meta_parts = Vec::new();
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

        if !session.subagents.is_empty() {
            card_col = card_col.with_child(self.render_subagents_tree(
                &session.subagents,
                appearance,
            ));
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

    fn animated_status_badge(&self, status: &CockpitSessionStatus) -> (String, ColorU) {
        let spinner = self.spinner_glyph();
        match status {
            CockpitSessionStatus::Blocked { reason, .. } => {
                let alpha = self.pulse_alpha(190, 255);
                match reason {
                    BlockedReason::PermissionRequest => {
                        ("▲ APPROVAL".to_string(), ColorU::new(217, 119, 6, alpha))
                    }
                    BlockedReason::QuestionAsked => {
                        ("▲ QUESTION".to_string(), ColorU::new(234, 88, 12, alpha))
                    }
                    BlockedReason::NeedsInput => {
                        ("▲ INPUT".to_string(), ColorU::new(217, 119, 6, alpha))
                    }
                }
            }
            CockpitSessionStatus::Failed { .. } => {
                ("✕ FAILED".to_string(), ColorU::new(220, 38, 38, 255))
            }
            CockpitSessionStatus::Working => (
                format!("{spinner} WORKING"),
                ColorU::new(16, 185, 129, 255),
            ),
            CockpitSessionStatus::Idle => {
                ("○ IDLE".to_string(), ColorU::new(100, 116, 139, 255))
            }
            CockpitSessionStatus::Done => {
                ("✓ DONE".to_string(), ColorU::new(37, 99, 235, 255))
            }
            CockpitSessionStatus::Cancelled => {
                ("■ STOPPED".to_string(), ColorU::new(107, 114, 128, 255))
            }
        }
    }

    fn render_subagents_tree(
        &self,
        subagents: &[SubagentInfo],
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let sub_color = theme.sub_text_color(theme.background()).into_solid();

        let active_count = subagents
            .iter()
            .filter(|s| s.status.is_working() || s.status.needs_attention())
            .count();
        let header_label = if active_count > 0 {
            format!(
                "Subagents ({active_count} active / {})",
                subagents.len()
            )
        } else {
            format!("Subagents ({})", subagents.len())
        };

        let mut tree = Flex::column()
            .with_spacing(3.)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(
                Text::new_inline(header_label, ui_font, 9.5)
                    .with_color(sub_color)
                    .with_style(Properties {
                        weight: Weight::Semibold,
                        ..Default::default()
                    })
                    .finish(),
            );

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
                    ("▲", ColorU::new(245, 158, 11, self.pulse_alpha(175, 255)))
                }
                CockpitSessionStatus::Failed { .. } => ("✕", ColorU::new(239, 68, 68, 255)),
                CockpitSessionStatus::Done => ("✓", ColorU::new(34, 197, 94, 220)),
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
                        Text::new_inline(truncate_label(title, 34), ui_font, 10.)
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
            .with_horizontal_padding(6.)
            .with_vertical_padding(5.)
            .with_background(internal_colors::fg_overlay_2(theme))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
            .with_margin_top(2.)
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

fn render_empty_sessions_hint(
    theme: &warp_core::ui::theme::WarpTheme,
    ui_font: warpui::fonts::FamilyId,
) -> Box<dyn Element> {
    Container::new(
        Text::new(
            "No active CLI agent sessions.\nLaunch one below or run claude / codex / agy / gemini / opencode in any terminal.",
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
