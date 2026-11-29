use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use local_agent_cockpit::{
    BlockedReason, CockpitFilter, CockpitProjectGroup, CockpitSession, CockpitSessionStatus,
    SubagentInfo, WorktreeInfo,
};
use pathfinder_color::ColorU;
use pathfinder_geometry::vector::vec2f;
use warp_core::ui::icons::Icon;
use warp_core::ui::theme::Fill as WarpThemeFill;
use warp_core::ui::theme::color::internal_colors;
use warpui::elements::{
    Border, ChildAnchor, ClippedScrollStateHandle, ClippedScrollable, ConstrainedBox, Container,
    CornerRadius, CrossAxisAlignment, DispatchEventResult, DropShadow, Element, Empty,
    EventHandler, Expanded, Fill, Flex, Hoverable, MainAxisAlignment, MainAxisSize,
    MouseStateHandle, OffsetPositioning, ParentAnchor, ParentElement, ParentOffsetBounds, Radius,
    ScrollbarWidth, Shrinkable, Stack, Text,
};
use warpui::fonts::{Properties, Weight};
use warpui::platform::Cursor;
use warpui::r#async::{SpawnedFutureHandle, Timer};
use warpui::ui_components::components::UiComponent;
use warpui::{
    AppContext, Entity, EntityId, EventContext, FocusContext, SingletonEntity, TypedActionView,
    View, ViewContext,
};

use super::model::{LocalCockpitModel, LocalCockpitModelEvent, TERMINAL_SESSION_AGENT_ID};
use crate::appearance::Appearance;
use crate::terminal::CLIAgent;
use crate::ui_components::buttons::icon_button_with_color;

const SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const ANIMATION_TICK_INTERVAL: Duration = Duration::from_millis(120);
const DOUBLE_CLICK_THRESHOLD: Duration = Duration::from_millis(400);
const MAX_VISIBLE_SUBAGENTS_PER_CARD: usize = 5;

#[derive(Clone, Debug)]
pub enum LocalCockpitAction {
    SetFilter(CockpitFilter),
    ToggleGroupByProject,
    ToggleGroupCollapsed(String),
    ToggleLauncherMenu,
    CloseLauncherMenu,
    BlankAreaClick,
    ToggleWorktreesCollapsed,
    LaunchAgent(String),
    LaunchTerminal,
    JumpToNextBlocked,
    OpenConfig,
    FocusSession(EntityId),
    CloseSession(EntityId),
    InterruptSession(EntityId),
    OpenDiff {
        path: PathBuf,
        terminal_view_id: Option<EntityId>,
    },
    LaunchInExistingWorktree(PathBuf),
    OpenWorktreeTab(PathBuf),
    RemoveWorktree(PathBuf),
}

#[derive(Clone, Debug)]
pub enum LocalCockpitEvent {
    FocusTerminal {
        terminal_view_id: EntityId,
    },
    CloseTerminal {
        terminal_view_id: EntityId,
    },
    InterruptTerminal {
        terminal_view_id: EntityId,
    },
    OpenDiffForPath {
        path: PathBuf,
        terminal_view_id: Option<EntityId>,
    },
    #[allow(dead_code)]
    LaunchAgentInNewWorktree {
        agent_id: String,
        repo_dir: PathBuf,
        branch_name: String,
    },
    LaunchAgentInActiveDirectory {
        agent_id: String,
    },
    LaunchAgentInDirectory {
        agent_id: String,
        dir: PathBuf,
    },
    NewTerminalInActiveDirectory,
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
struct HeaderMouseStates {
    new_agent: MouseStateHandle,
    config: MouseStateHandle,
}

pub struct LocalCockpitView {
    scroll_state: ClippedScrollStateHandle,
    filter: CockpitFilter,
    group_by_project: bool,
    collapsed_groups: HashSet<String>,
    launcher_menu_open: bool,
    worktrees_collapsed: bool,
    last_blank_click_at: Option<Instant>,
    anim_tick: u64,
    _anim_timer: Option<SpawnedFutureHandle>,
    header_states: HeaderMouseStates,
    hover_states: RefCell<HashMap<String, MouseStateHandle>>,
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
                self.launcher_menu_open = false;
                ctx.notify();
            }
            LocalCockpitAction::ToggleGroupByProject => {
                self.group_by_project = !self.group_by_project;
                self.launcher_menu_open = false;
                ctx.notify();
            }
            LocalCockpitAction::ToggleGroupCollapsed(key) => {
                if !self.collapsed_groups.remove(key) {
                    self.collapsed_groups.insert(key.clone());
                }
                ctx.notify();
            }
            LocalCockpitAction::ToggleLauncherMenu => {
                self.launcher_menu_open = !self.launcher_menu_open;
                if self.launcher_menu_open {
                    LocalCockpitModel::handle(ctx).update(ctx, |model, ctx| {
                        model.reload_registry(ctx);
                    });
                }
                ctx.notify();
            }
            LocalCockpitAction::CloseLauncherMenu => {
                if self.launcher_menu_open {
                    self.launcher_menu_open = false;
                    ctx.notify();
                }
            }
            LocalCockpitAction::BlankAreaClick => {
                if self.launcher_menu_open {
                    self.launcher_menu_open = false;
                    self.last_blank_click_at = None;
                    ctx.notify();
                    return;
                }
                let now = Instant::now();
                let is_double_click = self
                    .last_blank_click_at
                    .is_some_and(|prev| now.duration_since(prev) <= DOUBLE_CLICK_THRESHOLD);
                if is_double_click {
                    self.last_blank_click_at = None;
                    ctx.emit(LocalCockpitEvent::NewTerminalInActiveDirectory);
                } else {
                    self.last_blank_click_at = Some(now);
                }
            }
            LocalCockpitAction::ToggleWorktreesCollapsed => {
                self.worktrees_collapsed = !self.worktrees_collapsed;
                if !self.worktrees_collapsed {
                    LocalCockpitModel::handle(ctx).update(ctx, |model, ctx| {
                        model.refresh_worktrees(ctx);
                    });
                }
                ctx.notify();
            }
            LocalCockpitAction::LaunchAgent(agent_id) => {
                self.launcher_menu_open = false;
                ctx.emit(LocalCockpitEvent::LaunchAgentInActiveDirectory {
                    agent_id: agent_id.clone(),
                });
                ctx.notify();
            }
            LocalCockpitAction::LaunchTerminal => {
                self.launcher_menu_open = false;
                ctx.emit(LocalCockpitEvent::NewTerminalInActiveDirectory);
                ctx.notify();
            }
            LocalCockpitAction::JumpToNextBlocked => {
                self.launcher_menu_open = false;
                ctx.emit(LocalCockpitEvent::JumpToNextBlockedAgent);
            }
            LocalCockpitAction::OpenConfig => {
                self.launcher_menu_open = false;
                ctx.emit(LocalCockpitEvent::OpenCliAgentsConfig);
            }
            LocalCockpitAction::FocusSession(terminal_view_id) => {
                self.launcher_menu_open = false;
                ctx.emit(LocalCockpitEvent::FocusTerminal {
                    terminal_view_id: *terminal_view_id,
                });
            }
            LocalCockpitAction::CloseSession(terminal_view_id) => {
                self.launcher_menu_open = false;
                ctx.emit(LocalCockpitEvent::CloseTerminal {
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
                self.launcher_menu_open = false;
                ctx.emit(LocalCockpitEvent::OpenDiffForPath {
                    path: path.clone(),
                    terminal_view_id: *terminal_view_id,
                });
            }
            LocalCockpitAction::LaunchInExistingWorktree(path) => {
                let agent_id = self.default_agent_id(ctx);
                ctx.emit(LocalCockpitEvent::LaunchAgentInDirectory {
                    agent_id,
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
            launcher_menu_open: false,
            worktrees_collapsed: true,
            last_blank_click_at: None,
            anim_tick: 0,
            _anim_timer: None,
            header_states: HeaderMouseStates::default(),
            hover_states: RefCell::new(HashMap::new()),
        };
        view.ensure_animation_loop(ctx);
        view
    }

    /// Opens the `+` launcher dropdown menu (invoked by keyboard shortcut).
    pub fn focus_branch_input(&mut self, ctx: &mut ViewContext<Self>) {
        self.launcher_menu_open = true;
        LocalCockpitModel::handle(ctx).update(ctx, |model, ctx| {
            model.reload_registry(ctx);
        });
        ctx.notify();
    }

    fn default_agent_id(&self, app: &AppContext) -> String {
        let model = LocalCockpitModel::as_ref(app);
        model
            .installed_agents()
            .first()
            .copied()
            .or_else(|| model.all_agents().first())
            .map(|a| a.id.clone())
            .unwrap_or_else(|| "claude".to_string())
    }

    fn hover_handle(&self, key: &str) -> MouseStateHandle {
        let mut map = self.hover_states.borrow_mut();
        if map.len() > 256 {
            map.retain(|_, h| is_mouse_over(h));
        }
        map.entry(key.to_string()).or_default().clone()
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

        let mut left = Flex::row()
            .with_spacing(7.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(
                Text::new_inline("Sessions", ui_font, 12.5)
                    .with_color(theme.foreground().into_solid())
                    .with_style(Properties {
                        weight: Weight::Semibold,
                        ..Default::default()
                    })
                    .finish(),
            );

        // Only surface a gentle amber pill when an agent genuinely needs human action.
        if summary.needs_attention > 0 {
            let attention_handle = self.hover_handle("hdr:attention");
            let count = summary.needs_attention;
            let pulse = self.pulse_alpha(28, 56);
            let pill = Hoverable::new(attention_handle, move |state| {
                let bg = ColorU::new(
                    245,
                    158,
                    11,
                    if state.is_hovered() {
                        pulse.saturating_add(24)
                    } else {
                        pulse
                    },
                );
                render_soft_badge(
                    &format!("▲ {count}"),
                    ColorU::new(251, 191, 36, 255),
                    bg,
                    ui_font,
                )
            })
            .on_click(|ctx, _, _| {
                ctx.dispatch_typed_action(LocalCockpitAction::JumpToNextBlocked);
            })
            .with_cursor(Cursor::PointingHand)
            .finish();
            left = left.with_child(pill);
        }

        let new_agent_tooltip = appearance
            .ui_builder()
            .tool_tip("New Agent or Terminal".to_string())
            .build()
            .finish();
        let new_agent_btn = icon_button_with_color(
            appearance,
            Icon::Plus,
            self.launcher_menu_open,
            self.header_states.new_agent.clone(),
            if self.launcher_menu_open {
                theme.foreground()
            } else {
                sub_color
            },
        )
        .with_tooltip(move || new_agent_tooltip)
        .build()
        .on_click(|ctx, _, _| {
            ctx.dispatch_typed_action(LocalCockpitAction::ToggleLauncherMenu);
        })
        .with_cursor(Cursor::PointingHand)
        .finish();

        let config_tooltip = appearance
            .ui_builder()
            .tool_tip("Agent settings (~/.config/cadence/cli_agents.toml)".to_string())
            .build()
            .finish();
        let config_btn = icon_button_with_color(
            appearance,
            Icon::Settings,
            false,
            self.header_states.config.clone(),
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
        .with_horizontal_padding(4.)
        .with_padding_bottom(6.)
        .finish()
    }

    fn render_launcher_menu(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let model = LocalCockpitModel::as_ref(app);
        let fg_color = theme.foreground().into_solid();
        let sub_color = theme.sub_text_color(theme.background()).into_solid();
        let hover_bg = internal_colors::fg_overlay_2(theme);

        let installed = model.installed_agents();
        let agents_to_show: Vec<_> = if installed.is_empty() {
            model.ordered_agents().into_iter().take(6).collect()
        } else {
            installed
        };

        let mut menu_col = Flex::column()
            .with_spacing(1.)
            .with_main_axis_size(MainAxisSize::Min);

        for agent in agents_to_show {
            let agent_id = agent.id.clone();
            let display_name = agent.display_name.clone();
            let is_installed = agent.installed;
            let handle = self.hover_handle(&format!("menu_agent:{}", agent.id));

            let item = Hoverable::new(handle, move |state| {
                let hovered = state.is_hovered();
                let avatar = render_agent_avatar_sized(&agent_id, theme, 10., 3.);
                let label_color = if is_installed || hovered {
                    fg_color
                } else {
                    sub_color
                };
                let row = Flex::row()
                    .with_spacing(8.)
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_main_axis_size(MainAxisSize::Max)
                    .with_child(avatar)
                    .with_child(
                        Text::new_inline(display_name.clone(), ui_font, 12.)
                            .with_color(label_color)
                            .with_style(Properties {
                                weight: Weight::Medium,
                                ..Default::default()
                            })
                            .finish(),
                    )
                    .finish();

                let bg: Fill = if hovered {
                    hover_bg.into()
                } else {
                    Fill::None
                };

                Container::new(row)
                    .with_horizontal_padding(8.)
                    .with_vertical_padding(5.5)
                    .with_background(bg)
                    .with_corner_radius(CornerRadius::with_all(Radius::Pixels(5.)))
                    .finish()
            })
            .on_click({
                let agent_id = agent.id.clone();
                move |ctx, _, _| {
                    ctx.dispatch_typed_action(LocalCockpitAction::LaunchAgent(agent_id.clone()));
                }
            })
            .with_cursor(Cursor::PointingHand)
            .finish();

            menu_col = menu_col.with_child(item);
        }

        // Subtle separator between Agents and plain Terminal.
        menu_col = menu_col.with_child(
            Container::new(
                Container::new(
                    ConstrainedBox::new(Empty::new().finish())
                        .with_height(1.)
                        .finish(),
                )
                .with_background(internal_colors::fg_overlay_2(theme))
                .finish(),
            )
            .with_vertical_padding(4.)
            .with_horizontal_padding(6.)
            .finish(),
        );

        let term_handle = self.hover_handle("menu_terminal");
        let term_item = Hoverable::new(term_handle, move |state| {
            let hovered = state.is_hovered();
            let icon_badge = Container::new(
                ConstrainedBox::new(
                    Icon::Terminal
                        .to_warpui_icon(WarpThemeFill::Solid(if hovered {
                            fg_color
                        } else {
                            sub_color
                        }))
                        .finish(),
                )
                .with_width(10.)
                .with_height(10.)
                .finish(),
            )
            .with_uniform_padding(3.)
            .with_background(internal_colors::fg_overlay_2(theme))
            .with_corner_radius(CornerRadius::with_all(Radius::Percentage(50.)))
            .finish();

            let row = Flex::row()
                .with_spacing(8.)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_main_axis_size(MainAxisSize::Max)
                .with_child(icon_badge)
                .with_child(
                    Text::new_inline("Terminal", ui_font, 12.)
                        .with_color(fg_color)
                        .with_style(Properties {
                            weight: Weight::Medium,
                            ..Default::default()
                        })
                        .finish(),
                )
                .finish();

            let bg: Fill = if hovered {
                hover_bg.into()
            } else {
                Fill::None
            };

            Container::new(row)
                .with_horizontal_padding(8.)
                .with_vertical_padding(5.5)
                .with_background(bg)
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(5.)))
                .finish()
        })
        .on_click(|ctx, _, _| {
            ctx.dispatch_typed_action(LocalCockpitAction::LaunchTerminal);
        })
        .with_cursor(Cursor::PointingHand)
        .finish();

        menu_col = menu_col.with_child(term_item);

        EventHandler::new(
            ConstrainedBox::new(
                Container::new(menu_col.finish())
                    .with_uniform_padding(5.)
                    .with_background(internal_colors::neutral_1(theme))
                    .with_border(
                        Border::all(1.).with_border_fill(internal_colors::fg_overlay_2(theme)),
                    )
                    .with_corner_radius(CornerRadius::with_all(Radius::Pixels(8.)))
                    .with_drop_shadow(DropShadow::default())
                    .finish(),
            )
            .with_width(184.)
            .finish(),
        )
        .on_left_mouse_down(|_, _, _| DispatchEventResult::StopPropagation)
        .finish()
    }

    fn render_filter_row(&self, app: &AppContext) -> Box<dyn Element> {
        let model = LocalCockpitModel::as_ref(app);
        let summary = model.summary();

        // Progressive disclosure: hide filter controls completely when there's 0–1 session.
        if summary.total <= 1 && self.filter == CockpitFilter::All {
            return Empty::new().finish();
        }

        let appearance = Appearance::as_ref(app);
        let mut tabs = Flex::row()
            .with_spacing(2.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min);

        let all_label = format!("All {}", summary.total);
        tabs = tabs.with_child(render_filter_tab(
            appearance,
            &all_label,
            self.filter == CockpitFilter::All,
            false,
            self.hover_handle("flt:all"),
            |ctx| ctx.dispatch_typed_action(LocalCockpitAction::SetFilter(CockpitFilter::All)),
        ));

        if summary.needs_attention > 0 || self.filter == CockpitFilter::NeedsAttention {
            let blocked_label = if summary.needs_attention > 0 {
                format!("Blocked {}", summary.needs_attention)
            } else {
                "Blocked".to_string()
            };
            tabs = tabs.with_child(render_filter_tab(
                appearance,
                &blocked_label,
                self.filter == CockpitFilter::NeedsAttention,
                summary.needs_attention > 0 && self.filter != CockpitFilter::NeedsAttention,
                self.hover_handle("flt:blocked"),
                |ctx| {
                    ctx.dispatch_typed_action(LocalCockpitAction::SetFilter(
                        CockpitFilter::NeedsAttention,
                    ))
                },
            ));
        }

        if summary.working > 0 || self.filter == CockpitFilter::Working {
            let active_label = if summary.working > 0 {
                format!("Active {}", summary.working)
            } else {
                "Active".to_string()
            };
            tabs = tabs.with_child(render_filter_tab(
                appearance,
                &active_label,
                self.filter == CockpitFilter::Working,
                false,
                self.hover_handle("flt:active"),
                |ctx| {
                    ctx.dispatch_typed_action(LocalCockpitAction::SetFilter(CockpitFilter::Working))
                },
            ));
        }

        if summary.done > 0 || self.filter == CockpitFilter::Done {
            let done_label = if summary.done > 0 {
                format!("Done {}", summary.done)
            } else {
                "Done".to_string()
            };
            tabs = tabs.with_child(render_filter_tab(
                appearance,
                &done_label,
                self.filter == CockpitFilter::Done,
                false,
                self.hover_handle("flt:done"),
                |ctx| ctx.dispatch_typed_action(LocalCockpitAction::SetFilter(CockpitFilter::Done)),
            ));
        }

        let group_count = model.grouped_sessions(CockpitFilter::All, "").len();
        let right: Box<dyn Element> = if group_count > 1 || !self.group_by_project {
            let label = if self.group_by_project {
                "Grouped"
            } else {
                "Flat"
            };
            render_ghost_text_button(
                appearance,
                label,
                false,
                self.hover_handle("flt:group_toggle"),
                |ctx| {
                    ctx.dispatch_typed_action(LocalCockpitAction::ToggleGroupByProject);
                },
            )
        } else {
            Empty::new().finish()
        };

        Container::new(
            Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(tabs.finish())
                .with_child(right)
                .finish(),
        )
        .with_horizontal_padding(2.)
        .with_padding_bottom(8.)
        .finish()
    }

    fn render_sessions_section(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let model = LocalCockpitModel::as_ref(app);

        let mut col = Flex::column()
            .with_spacing(10.)
            .with_main_axis_size(MainAxisSize::Min);

        if self.group_by_project {
            let groups = model.grouped_sessions(self.filter, "");
            if groups.is_empty() {
                col = col.with_child(self.render_empty_state(app));
            } else {
                for group in groups {
                    col = col.with_child(self.render_project_group(&group, model, appearance));
                }
            }
        } else {
            let sessions = model.sorted_sessions(self.filter, "");
            if sessions.is_empty() {
                col = col.with_child(self.render_empty_state(app));
            } else {
                let active_tid = model.active_terminal_view_id();
                let mut rows = Flex::column()
                    .with_spacing(2.)
                    .with_main_axis_size(MainAxisSize::Min);
                for session in sessions {
                    let terminal_id = model.terminal_id_for_session(&session.id);
                    let is_active = terminal_id.is_some() && terminal_id == active_tid;
                    rows = rows.with_child(self.render_session_row(
                        session,
                        terminal_id,
                        is_active,
                        true,
                        appearance,
                    ));
                }
                col = col.with_child(rows.finish());
            }
        }

        Container::new(col.finish()).with_padding_bottom(10.).finish()
    }

    fn render_empty_state(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let sub_color = theme.sub_text_color(theme.background()).into_solid();

        if self.filter != CockpitFilter::All {
            return Container::new(
                Text::new_inline("No matching agents", ui_font, 11.5)
                    .with_color(sub_color)
                    .finish(),
            )
            .with_horizontal_padding(6.)
            .with_vertical_padding(12.)
            .finish();
        }

        let col = Flex::column()
            .with_spacing(5.)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(
                Text::new_inline("No active agents", ui_font, 12.)
                    .with_color(theme.foreground().into_solid())
                    .with_style(Properties {
                        weight: Weight::Medium,
                        ..Default::default()
                    })
                    .finish(),
            )
            .with_child(
                Text::new(
                    "Click + above to start an Agent or Terminal.",
                    ui_font,
                    11.,
                )
                .with_color(sub_color)
                .finish(),
            )
            .finish();

        Container::new(col)
            .with_horizontal_padding(6.)
            .with_vertical_padding(12.)
            .finish()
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
        let display_name = truncate_label(&group.display_name, 26);
        let count_label = format!("{}", group.sessions.len());
        let needs_attention = group.needs_attention;
        let working = group.working;
        let spinner = self.spinner_glyph();
        let pulse_alpha = self.pulse_alpha(28, 56);
        let fg_color = theme.foreground().into_solid();
        let sub_color = theme.sub_text_color(theme.background()).into_solid();
        let hover_bg = internal_colors::fg_overlay_1(theme);
        let group_handle = self.hover_handle(&format!("grp:{}", group.key));

        let group_header = Hoverable::new(group_handle, move |mouse_state| {
            let hovered = mouse_state.is_hovered();
            let left = Flex::row()
                .with_spacing(5.)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_main_axis_size(MainAxisSize::Min)
                .with_child(
                    Text::new_inline(chevron.to_string(), ui_font, 9.5)
                        .with_color(sub_color)
                        .finish(),
                )
                .with_child(
                    Text::new_inline(display_name.clone(), ui_font, 11.)
                        .with_color(if hovered { fg_color } else { sub_color })
                        .with_style(Properties {
                            weight: Weight::Medium,
                            ..Default::default()
                        })
                        .finish(),
                )
                .finish();

            let mut right = Flex::row()
                .with_spacing(6.)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_main_axis_size(MainAxisSize::Min);

            // Only show aggregate status glyphs on the group header when collapsed,
            // avoiding duplicate visual noise while children are already visible.
            if is_collapsed {
                if needs_attention > 0 {
                    right = right.with_child(render_soft_badge(
                        &format!("▲ {needs_attention}"),
                        ColorU::new(251, 191, 36, 255),
                        ColorU::new(245, 158, 11, pulse_alpha),
                        ui_font,
                    ));
                } else if working > 0 {
                    right = right.with_child(
                        Text::new_inline(spinner.to_string(), ui_font, 11.)
                            .with_color(ColorU::new(52, 211, 153, 235))
                            .finish(),
                    );
                }
            }

            right = right.with_child(
                Text::new_inline(count_label.clone(), ui_font, 10.)
                    .with_color(sub_color)
                    .finish(),
            );

            let row = Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(left)
                .with_child(right.finish())
                .finish();

            let bg: Fill = if hovered {
                hover_bg.into()
            } else {
                Fill::None
            };

            Container::new(row)
                .with_horizontal_padding(6.)
                .with_vertical_padding(3.5)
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
            .with_spacing(2.)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(group_header);

        if !is_collapsed {
            let active_tid = model.active_terminal_view_id();
            let mut rows = Flex::column()
                .with_spacing(2.)
                .with_main_axis_size(MainAxisSize::Min);
            for session in &group.sessions {
                let terminal_id = model.terminal_id_for_session(&session.id);
                let is_active = terminal_id.is_some() && terminal_id == active_tid;
                rows = rows.with_child(self.render_session_row(
                    session,
                    terminal_id,
                    is_active,
                    false,
                    appearance,
                ));
            }
            group_col = group_col.with_child(rows.finish());
        }

        group_col.finish()
    }

    fn render_session_row(
        &self,
        session: &CockpitSession,
        terminal_id: Option<EntityId>,
        is_active: bool,
        show_repo_name: bool,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let fg_color = theme.foreground().into_solid();
        let sub_color = theme.sub_text_color(theme.background()).into_solid();
        let row_hover_bg = internal_colors::fg_overlay_1(theme);
        let active_bg = internal_colors::fg_overlay_3(theme);
        let active_border = internal_colors::fg_overlay_4(theme);
        let is_plain_terminal = session.agent_id == TERMINAL_SESSION_AGENT_ID;
        let needs_attention = session.status.needs_attention();
        let blocked_bg = ColorU::new(245, 158, 11, 18);
        let blocked_border = ColorU::new(245, 158, 11, self.pulse_alpha(65, 145));

        // Primary title: task summary/prompt first; agent name only if no summary yet.
        let summary_title = match &session.status {
            CockpitSessionStatus::Blocked { message, .. }
            | CockpitSessionStatus::Failed { message } => message
                .as_deref()
                .or(session.summary.as_deref())
                .or(session.tool_name.as_deref()),
            _ => session.summary.as_deref().or(session.tool_name.as_deref()),
        }
        .map(|s| truncate_label(s, 36));

        let has_distinct_summary = summary_title.is_some();
        let primary_title = summary_title.unwrap_or_else(|| session.agent_name.clone());

        // Avoid repeating agent_name on row 2 when row 1 is already the agent_name,
        // and omit redundant "Terminal" subtitle on plain terminal tabs.
        let mut meta_parts = Vec::new();
        if has_distinct_summary && !is_plain_terminal {
            meta_parts.push(session.agent_name.clone());
        }
        if show_repo_name && let Some(repo) = session.repo_name.as_deref() {
            meta_parts.push(repo.to_string());
        }
        if let Some(branch) = session.branch.as_deref() {
            let prefix = if session.is_worktree { "wt:" } else { "" };
            meta_parts.push(format!("{prefix}{branch}"));
        }
        if session.dirty_files > 0 {
            meta_parts.push(format!("{} modified", session.dirty_files));
        }
        let meta_line = if meta_parts.is_empty() {
            None
        } else {
            Some(truncate_label(&meta_parts.join(" · "), 42))
        };

        let agent_id_clone = session.agent_id.clone();
        let status_clone = session.status.clone();
        let subagents_clone = session.subagents.clone();
        let spinner = self.spinner_glyph();
        let pulse_alpha = self.pulse_alpha(28, 60);

        let row_handle = self.hover_handle(&format!("sess_row:{}", session.id));
        let actions_handle = self.hover_handle(&format!("sess_act:{}", session.id));
        let actions_handle_for_click = actions_handle.clone();
        let diff_handle = self.hover_handle(&format!("sess_diff:{}", session.id));
        let stop_handle = self.hover_handle(&format!("sess_stop:{}", session.id));
        let actions_mouse_over = is_mouse_over(&actions_handle);

        let cwd_for_diff = session.cwd.clone();
        let can_interrupt = terminal_id.is_some()
            && matches!(
                session.status,
                CockpitSessionStatus::Working | CockpitSessionStatus::Blocked { .. }
            );
        let has_hover_actions = cwd_for_diff.is_some() || can_interrupt;
        let overlay_bg = theme.background();
        let icon_hover_bg = internal_colors::fg_overlay_2(theme);

        let hoverable = Hoverable::new(row_handle, move |row_state| {
            let hovered = row_state.is_hovered() || actions_mouse_over;
            let show_actions = hovered && has_hover_actions;

            let avatar = render_agent_avatar(&agent_id_clone, theme);
            let status_el: Box<dyn Element> = if show_actions {
                ConstrainedBox::new(Empty::new().finish())
                    .with_width(if can_interrupt && cwd_for_diff.is_some() {
                        44.
                    } else {
                        22.
                    })
                    .finish()
            } else {
                render_minimal_status(&status_clone, spinner, pulse_alpha, ui_font)
            };

            let top_row = Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_spacing(8.)
                .with_child(
                    Shrinkable::new(
                        1.,
                        Flex::row()
                            .with_spacing(8.)
                            .with_cross_axis_alignment(CrossAxisAlignment::Center)
                            .with_main_axis_size(MainAxisSize::Min)
                            .with_child(avatar)
                            .with_child(
                                Shrinkable::new(
                                    1.,
                                    Text::new_inline(primary_title.clone(), ui_font, 12.)
                                        .with_color(fg_color)
                                        .with_style(Properties {
                                            weight: if is_active {
                                                Weight::Semibold
                                            } else {
                                                Weight::Medium
                                            },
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

            let mut content_col = Flex::column()
                .with_spacing(2.5)
                .with_main_axis_size(MainAxisSize::Min)
                .with_child(top_row);

            if let Some(meta) = &meta_line {
                content_col = content_col.with_child(
                    Container::new(
                        Text::new_inline(meta.clone(), ui_font, 10.5)
                            .with_color(sub_color)
                            .finish(),
                    )
                    .with_padding_left(26.)
                    .finish(),
                );
            }

            if !subagents_clone.is_empty() {
                content_col = content_col.with_child(render_subagents_tree(
                    &subagents_clone,
                    spinner,
                    pulse_alpha,
                    theme,
                    ui_font,
                ));
            }

            let bg: Fill = if needs_attention {
                if hovered || is_active {
                    ColorU::new(245, 158, 11, 32).into()
                } else {
                    blocked_bg.into()
                }
            } else if is_active {
                active_bg.into()
            } else if hovered {
                row_hover_bg.into()
            } else {
                Fill::None
            };

            let mut row_container = Container::new(content_col.finish())
                .with_horizontal_padding(7.)
                .with_vertical_padding(6.5)
                .with_background(bg)
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(7.)));

            if needs_attention {
                row_container = row_container
                    .with_border(Border::all(1.).with_border_fill(blocked_border));
            } else if is_active {
                row_container = row_container
                    .with_border(Border::all(1.).with_border_fill(active_border));
            }

            let mut stack = Stack::new().with_child(row_container.finish());

            if show_actions {
                let mut action_row = Flex::row()
                    .with_spacing(2.)
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_main_axis_size(MainAxisSize::Min);

                if let Some(cwd) = cwd_for_diff.clone() {
                    let btn = Hoverable::new(diff_handle.clone(), move |st| {
                        let bg: Fill = if st.is_hovered() {
                            icon_hover_bg.into()
                        } else {
                            Fill::None
                        };
                        Container::new(
                            ConstrainedBox::new(
                                Icon::Diff
                                    .to_warpui_icon(WarpThemeFill::Solid(if st.is_hovered() {
                                        fg_color
                                    } else {
                                        sub_color
                                    }))
                                    .finish(),
                            )
                            .with_width(12.)
                            .with_height(12.)
                            .finish(),
                        )
                        .with_uniform_padding(4.)
                        .with_background(bg)
                        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
                        .finish()
                    })
                    .on_click(move |ctx, _, _| {
                        ctx.dispatch_typed_action(LocalCockpitAction::OpenDiff {
                            path: cwd.clone(),
                            terminal_view_id: terminal_id,
                        });
                    })
                    .with_cursor(Cursor::PointingHand)
                    .finish();
                    action_row = action_row.with_child(btn);
                }

                if let Some(tid) = terminal_id
                    && can_interrupt
                {
                    let btn = Hoverable::new(stop_handle.clone(), move |st| {
                        let bg: Fill = if st.is_hovered() {
                            ColorU::new(239, 68, 68, 36).into()
                        } else {
                            Fill::None
                        };
                        let color = if st.is_hovered() {
                            ColorU::new(248, 113, 113, 255)
                        } else {
                            ColorU::new(248, 113, 113, 195)
                        };
                        Container::new(
                            ConstrainedBox::new(
                                Icon::Stop
                                    .to_warpui_icon(WarpThemeFill::Solid(color))
                                    .finish(),
                            )
                            .with_width(11.)
                            .with_height(11.)
                            .finish(),
                        )
                        .with_uniform_padding(4.)
                        .with_background(bg)
                        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
                        .finish()
                    })
                    .on_click(move |ctx, _, _| {
                        ctx.dispatch_typed_action(LocalCockpitAction::InterruptSession(tid));
                    })
                    .with_cursor(Cursor::PointingHand)
                    .finish();
                    action_row = action_row.with_child(btn);
                }

                let overlay = Hoverable::new(actions_handle.clone(), move |_| {
                    Container::new(action_row.finish())
                        .with_horizontal_padding(2.)
                        .with_vertical_padding(1.)
                        .with_background(overlay_bg)
                        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(5.)))
                        .finish()
                })
                .finish();

                stack.add_positioned_overlay_child(
                    overlay,
                    OffsetPositioning::offset_from_parent(
                        vec2f(-5., 5.),
                        ParentOffsetBounds::WindowByPosition,
                        ParentAnchor::TopRight,
                        ChildAnchor::TopRight,
                    ),
                );
            }

            stack.finish()
        });

        if let Some(tid) = terminal_id {
            hoverable
                .on_click(move |ctx, _, _| {
                    if !is_mouse_over(&actions_handle_for_click) {
                        ctx.dispatch_typed_action(LocalCockpitAction::FocusSession(tid));
                    }
                })
                .on_middle_click(move |ctx, _, _| {
                    ctx.dispatch_typed_action(LocalCockpitAction::CloseSession(tid));
                })
                .with_cursor(Cursor::PointingHand)
                .finish()
        } else {
            hoverable.finish()
        }
    }

    fn render_worktrees_section(&self, app: &AppContext) -> Box<dyn Element> {
        let model = LocalCockpitModel::as_ref(app);
        let Some(repo_root) = model.active_repo_root() else {
            return Empty::new().finish();
        };

        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let wt_count = model.active_worktrees().len();
        let repo_name = repo_root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "repo".to_string());

        let subtitle = if model.is_refreshing_worktrees() {
            format!("{repo_name} · syncing…")
        } else {
            format!("{repo_name} · {wt_count}")
        };

        let header = render_collapsible_section_header(
            appearance,
            "Worktrees",
            Some(&subtitle),
            !self.worktrees_collapsed,
            self.hover_handle("wt:header"),
            |ctx| {
                ctx.dispatch_typed_action(LocalCockpitAction::ToggleWorktreesCollapsed);
            },
        );

        let mut col = Flex::column()
            .with_spacing(3.)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(render_subtle_divider(theme))
            .with_child(header);

        if !self.worktrees_collapsed {
            if let Some(err) = model.worktree_error() {
                col = col.with_child(
                    Container::new(
                        Text::new(truncate_label(err, 90), ui_font, 10.5)
                            .with_color(ColorU::new(248, 113, 113, 255))
                            .finish(),
                    )
                    .with_horizontal_padding(6.)
                    .finish(),
                );
            }

            for wt in model.active_worktrees() {
                let key = wt.path.to_string_lossy().to_string();
                col = col.with_child(self.render_worktree_row(wt, &key, appearance));
            }
        }

        col.finish()
    }

    fn render_worktree_row(
        &self,
        wt: &WorktreeInfo,
        key: &str,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let ui_font = appearance.ui_font_family();
        let fg = theme.foreground().into_solid();
        let sub = theme.sub_text_color(theme.background()).into_solid();
        let hover_bg = internal_colors::fg_overlay_1(theme);
        let ghost_hover_bg = internal_colors::fg_overlay_2(theme);

        let branch_label = truncate_label(wt.display_branch(), 22);
        let is_main = wt.is_main;
        let dirty = wt.dirty_files();
        let mut stats = Vec::new();
        let sha = wt.short_sha();
        if !sha.is_empty() {
            stats.push(sha.to_string());
        }
        if dirty > 0 {
            stats.push(format!("{dirty} modified"));
        }
        if wt.diff_added > 0 || wt.diff_deleted > 0 {
            stats.push(format!("+{}/-{}", wt.diff_added, wt.diff_deleted));
        }
        let stats_text = stats.join(" · ");

        let path_for_tab = wt.path.clone();
        let path_for_agent = wt.path.clone();
        let path_for_diff = wt.path.clone();
        let path_for_rm = wt.path.clone();

        let row_handle = self.hover_handle(&format!("wt_row:{key}"));
        let actions_handle = self.hover_handle(&format!("wt_act:{key}"));
        let actions_mouse_over = is_mouse_over(&actions_handle);
        let tab_handle = self.hover_handle(&format!("wt_tab:{key}"));
        let agent_handle = self.hover_handle(&format!("wt_agent:{key}"));
        let diff_handle = self.hover_handle(&format!("wt_diff:{key}"));
        let rm_handle = self.hover_handle(&format!("wt_rm:{key}"));

        Hoverable::new(row_handle, move |state| {
            let hovered = state.is_hovered() || actions_mouse_over;

            let mut left = Flex::row()
                .with_spacing(5.)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_main_axis_size(MainAxisSize::Min)
                .with_child(
                    ConstrainedBox::new(
                        Icon::GitBranch
                            .to_warpui_icon(WarpThemeFill::Solid(sub))
                            .finish(),
                    )
                    .with_width(11.)
                    .with_height(11.)
                    .finish(),
                )
                .with_child(
                    Text::new_inline(branch_label.clone(), ui_font, 11.5)
                        .with_color(fg)
                        .with_style(Properties {
                            weight: Weight::Medium,
                            ..Default::default()
                        })
                        .finish(),
                );

            if is_main {
                left = left.with_child(
                    Text::new_inline("main", ui_font, 10.)
                        .with_color(sub)
                        .finish(),
                );
            }

            let top = Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(left.finish())
                .with_child(
                    Text::new_inline(stats_text.clone(), ui_font, 10.)
                        .with_color(sub)
                        .finish(),
                )
                .finish();

            let mut col = Flex::column()
                .with_spacing(3.)
                .with_main_axis_size(MainAxisSize::Min)
                .with_child(top);

            if hovered {
                let p_tab = path_for_tab.clone();
                let p_agent = path_for_agent.clone();
                let p_diff = path_for_diff.clone();
                let p_rm = path_for_rm.clone();

                let mut actions = Flex::row()
                    .with_spacing(3.)
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_main_axis_size(MainAxisSize::Min)
                    .with_child(render_ghost_text_button_styled(
                        ui_font,
                        fg,
                        sub,
                        ghost_hover_bg,
                        "Tab",
                        false,
                        tab_handle.clone(),
                        move |ctx| {
                            ctx.dispatch_typed_action(LocalCockpitAction::OpenWorktreeTab(
                                p_tab.clone(),
                            ));
                        },
                    ))
                    .with_child(render_ghost_text_button_styled(
                        ui_font,
                        fg,
                        sub,
                        ghost_hover_bg,
                        "+ Agent",
                        false,
                        agent_handle.clone(),
                        move |ctx| {
                            ctx.dispatch_typed_action(
                                LocalCockpitAction::LaunchInExistingWorktree(p_agent.clone()),
                            );
                        },
                    ))
                    .with_child(render_ghost_text_button_styled(
                        ui_font,
                        fg,
                        sub,
                        ghost_hover_bg,
                        "Diff",
                        false,
                        diff_handle.clone(),
                        move |ctx| {
                            ctx.dispatch_typed_action(LocalCockpitAction::OpenDiff {
                                path: p_diff.clone(),
                                terminal_view_id: None,
                            });
                        },
                    ));

                if !is_main {
                    actions = actions.with_child(render_ghost_text_button_styled(
                        ui_font,
                        fg,
                        sub,
                        ghost_hover_bg,
                        "Remove",
                        true,
                        rm_handle.clone(),
                        move |ctx| {
                            ctx.dispatch_typed_action(LocalCockpitAction::RemoveWorktree(
                                p_rm.clone(),
                            ));
                        },
                    ));
                }

                let action_bar = Hoverable::new(actions_handle.clone(), move |_| {
                    Container::new(actions.finish())
                        .with_padding_left(14.)
                        .finish()
                })
                .finish();

                col = col.with_child(action_bar);
            }

            let bg: Fill = if hovered {
                hover_bg.into()
            } else {
                Fill::None
            };

            Container::new(col.finish())
                .with_horizontal_padding(7.)
                .with_vertical_padding(5.5)
                .with_background(bg)
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
                .finish()
        })
        .finish()
    }
}

impl View for LocalCockpitView {
    fn ui_name() -> &'static str {
        "LocalCockpitView"
    }

    fn on_focus(&mut self, focus_ctx: &FocusContext, ctx: &mut ViewContext<Self>) {
        if !focus_ctx.is_self_focused() && self.launcher_menu_open {
            self.launcher_menu_open = false;
            ctx.notify();
        }
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let menu_open = self.launcher_menu_open;

        let header = Container::new(self.render_header(app))
            .with_horizontal_padding(8.)
            .with_padding_top(8.)
            .finish();

        let scroll_body = EventHandler::new(
            Container::new(
                Flex::column()
                    .with_main_axis_size(MainAxisSize::Min)
                    .with_child(self.render_filter_row(app))
                    .with_child(self.render_sessions_section(app))
                    .with_child(self.render_worktrees_section(app))
                    .finish(),
            )
            .with_horizontal_padding(8.)
            .with_padding_bottom(8.)
            .finish(),
        )
        .on_left_mouse_down(move |ctx, _, _| {
            if menu_open {
                ctx.dispatch_typed_action(LocalCockpitAction::CloseLauncherMenu);
            }
            DispatchEventResult::StopPropagation
        })
        .finish();

        let scrollable = ClippedScrollable::vertical(
            self.scroll_state.clone(),
            scroll_body,
            ScrollbarWidth::Auto,
            theme.nonactive_ui_detail().into(),
            theme.active_ui_detail().into(),
            Fill::None,
        )
        .finish();

        // Double-clicking empty space below the list opens a new Terminal in the active tab's
        // directory; single-clicking dismisses the open `+` dropdown menu without opening a tab.
        let blank_area_handler = EventHandler::new(scrollable)
            .on_left_mouse_down(move |ctx, _, _| {
                ctx.dispatch_typed_action(LocalCockpitAction::BlankAreaClick);
                DispatchEventResult::StopPropagation
            })
            .finish();

        let content = Flex::column()
            .with_main_axis_size(MainAxisSize::Max)
            .with_child(header)
            .with_child(Expanded::new(1., blank_area_handler).finish())
            .finish();

        let mut stack = Stack::new().with_child(content);
        if self.launcher_menu_open {
            stack.add_positioned_overlay_child(
                self.render_launcher_menu(app),
                OffsetPositioning::offset_from_parent(
                    vec2f(-8., 36.),
                    ParentOffsetBounds::WindowByPosition,
                    ParentAnchor::TopRight,
                    ChildAnchor::TopRight,
                ),
            );
        }
        stack.finish()
    }
}

fn is_mouse_over(handle: &MouseStateHandle) -> bool {
    handle
        .lock()
        .map(|state| state.is_mouse_over_element())
        .unwrap_or(false)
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
    render_agent_avatar_sized(agent_id, theme, 11., 3.5)
}

fn render_agent_avatar_sized(
    agent_id: &str,
    theme: &warp_core::ui::theme::WarpTheme,
    icon_size: f32,
    pad: f32,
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
                .with_width(icon_size)
                .with_height(icon_size)
                .finish(),
        )
        .with_uniform_padding(pad)
        .with_background(bg)
        .with_corner_radius(CornerRadius::with_all(Radius::Percentage(50.)))
        .finish();
    }

    let sub = theme.sub_text_color(theme.background()).into_solid();
    Container::new(
        ConstrainedBox::new(
            Icon::Terminal
                .to_warpui_icon(WarpThemeFill::Solid(sub))
                .finish(),
        )
        .with_width(icon_size)
        .with_height(icon_size)
        .finish(),
    )
    .with_uniform_padding(pad)
    .with_background(internal_colors::fg_overlay_2(theme))
    .with_corner_radius(CornerRadius::with_all(Radius::Percentage(50.)))
    .finish()
}

fn render_minimal_status(
    status: &CockpitSessionStatus,
    spinner: &str,
    pulse_alpha: u8,
    font_family: warpui::fonts::FamilyId,
) -> Box<dyn Element> {
    match status {
        CockpitSessionStatus::Working => Text::new_inline(spinner.to_string(), font_family, 12.5)
            .with_color(ColorU::new(52, 211, 153, 240))
            .with_style(Properties {
                weight: Weight::Medium,
                ..Default::default()
            })
            .finish(),
        CockpitSessionStatus::Blocked { reason, .. } => {
            let label = match reason {
                BlockedReason::PermissionRequest => "Approval",
                BlockedReason::QuestionAsked => "Question",
                BlockedReason::NeedsInput => "Input",
            };
            render_soft_badge(
                label,
                ColorU::new(251, 191, 36, 255),
                ColorU::new(245, 158, 11, pulse_alpha),
                font_family,
            )
        }
        CockpitSessionStatus::Failed { .. } => Text::new_inline("✕".to_string(), font_family, 11.)
            .with_color(ColorU::new(248, 113, 113, 235))
            .with_style(Properties {
                weight: Weight::Semibold,
                ..Default::default()
            })
            .finish(),
        CockpitSessionStatus::Done => Text::new_inline("✓".to_string(), font_family, 11.)
            .with_color(ColorU::new(74, 222, 128, 185))
            .with_style(Properties {
                weight: Weight::Medium,
                ..Default::default()
            })
            .finish(),
        CockpitSessionStatus::Cancelled | CockpitSessionStatus::Idle => Empty::new().finish(),
    }
}

fn render_subagents_tree(
    subagents: &[SubagentInfo],
    spinner: &str,
    pulse_alpha: u8,
    theme: &warp_core::ui::theme::WarpTheme,
    ui_font: warpui::fonts::FamilyId,
) -> Box<dyn Element> {
    let sub_color = theme.sub_text_color(theme.background()).into_solid();
    let fg_color = theme.foreground().into_solid();

    let mut tree = Flex::column()
        .with_spacing(2.5)
        .with_main_axis_size(MainAxisSize::Min);

    let visible_count = subagents.len().min(MAX_VISIBLE_SUBAGENTS_PER_CARD);
    for (idx, sub) in subagents.iter().take(visible_count).enumerate() {
        let is_last = idx + 1 == visible_count && subagents.len() <= visible_count;
        let branch_glyph = if is_last { "└" } else { "├" };
        let (status_glyph, status_color) = match &sub.status {
            CockpitSessionStatus::Working => (spinner, ColorU::new(56, 189, 248, 235)),
            CockpitSessionStatus::Blocked { .. } => (
                "▲",
                ColorU::new(251, 191, 36, pulse_alpha.saturating_add(165)),
            ),
            CockpitSessionStatus::Failed { .. } => ("✕", ColorU::new(248, 113, 113, 235)),
            CockpitSessionStatus::Done => ("✓", ColorU::new(74, 222, 128, 180)),
            CockpitSessionStatus::Cancelled | CockpitSessionStatus::Idle => ("·", sub_color),
        };

        let indent_px = f32::from(sub.depth.saturating_sub(1).min(3)) * 8.;
        let label = sub
            .title
            .as_deref()
            .map(|t| truncate_label(t, 30))
            .unwrap_or_else(|| truncate_label(&sub.name, 26));

        let row = Flex::row()
            .with_spacing(5.)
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
                    .finish(),
            )
            .with_child(
                Shrinkable::new(
                    1.,
                    Text::new_inline(label, ui_font, 10.5)
                        .with_color(if matches!(sub.status, CockpitSessionStatus::Working) {
                            fg_color
                        } else {
                            sub_color
                        })
                        .finish(),
                )
                .finish(),
            )
            .finish();

        let row_el: Box<dyn Element> = if indent_px > 0. {
            Container::new(row).with_padding_left(indent_px).finish()
        } else {
            row
        };
        tree = tree.with_child(row_el);
    }

    if subagents.len() > visible_count {
        let remaining = subagents.len() - visible_count;
        tree = tree.with_child(
            Text::new_inline(format!("└ +{remaining} more"), ui_font, 9.5)
                .with_color(sub_color)
                .finish(),
        );
    }

    Container::new(tree.finish())
        .with_padding_left(26.)
        .with_padding_top(3.)
        .finish()
}

fn render_collapsible_section_header(
    appearance: &Appearance,
    title: &str,
    subtitle: Option<&str>,
    expanded: bool,
    mouse_handle: MouseStateHandle,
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

    Hoverable::new(mouse_handle, move |mouse_state| {
        let hovered = mouse_state.is_hovered();
        let left = Flex::row()
            .with_spacing(5.)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(
                Text::new_inline(chevron.to_string(), ui_font, 9.5)
                    .with_color(sub_color)
                    .finish(),
            )
            .with_child(
                Text::new_inline(title.clone(), ui_font, 11.)
                    .with_color(if hovered { fg_color } else { sub_color })
                    .with_style(Properties {
                        weight: Weight::Medium,
                        ..Default::default()
                    })
                    .finish(),
            )
            .finish();

        let right: Box<dyn Element> = if let Some(sub) = &subtitle {
            Text::new_inline(sub.clone(), ui_font, 10.)
                .with_color(sub_color)
                .finish()
        } else {
            Empty::new().finish()
        };

        let row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(left)
            .with_child(right)
            .finish();

        let bg: Fill = if hovered {
            hover_bg.into()
        } else {
            Fill::None
        };

        Container::new(row)
            .with_horizontal_padding(6.)
            .with_vertical_padding(4.)
            .with_background(bg)
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(5.)))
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
    .with_margin_bottom(6.)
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
    mouse_handle: MouseStateHandle,
    on_click: impl Fn(&mut EventContext) + 'static,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let ui_font = appearance.ui_font_family();
    let active_bg = internal_colors::fg_overlay_2(theme);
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

    Hoverable::new(mouse_handle, move |mouse_state| {
        let hovered = mouse_state.is_hovered();
        let bg: Fill = if active {
            active_bg.into()
        } else if hovered {
            hover_bg.into()
        } else {
            Fill::None
        };
        let text_color = if active || hovered { hover_fg } else { fg };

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
        .with_vertical_padding(2.5)
        .with_background(bg)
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
    mouse_handle: MouseStateHandle,
    on_click: impl Fn(&mut EventContext) + 'static,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    render_ghost_text_button_styled(
        appearance.ui_font_family(),
        theme.foreground().into_solid(),
        theme.sub_text_color(theme.background()).into_solid(),
        internal_colors::fg_overlay_2(theme),
        label,
        danger,
        mouse_handle,
        on_click,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_ghost_text_button_styled(
    ui_font: warpui::fonts::FamilyId,
    fg: ColorU,
    sub: ColorU,
    normal_hover_bg: WarpThemeFill,
    label: &str,
    danger: bool,
    mouse_handle: MouseStateHandle,
    on_click: impl Fn(&mut EventContext) + 'static,
) -> Box<dyn Element> {
    let fg_idle = if danger {
        ColorU::new(248, 113, 113, 195)
    } else {
        sub
    };
    let fg_hover = if danger {
        ColorU::new(248, 113, 113, 255)
    } else {
        fg
    };
    let hover_bg = if danger {
        ColorU::new(239, 68, 68, 32).into()
    } else {
        normal_hover_bg
    };
    let label = label.to_string();

    Hoverable::new(mouse_handle, move |mouse_state| {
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
