use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use pathfinder_color::ColorU;
use pathfinder_geometry::rect::RectF;
use pathfinder_geometry::vector::{Vector2F, vec2f};
use warpui::elements::{
    Border, CornerRadius, DropShadow, Element, Fill, Point, Radius, SelectableElement,
};
use warpui::event::DispatchedEvent;
use warpui::{
    AfterLayoutContext, AppContext, ClipBounds, EventContext, LayoutContext, PaintContext,
    SizeConstraint,
};

/// Repaint interval (~42 fps) while a tab card is actively animating.
/// When no tab is running or blocked, this overlay is not mounted and incurs zero timer overhead.
const ANIMATION_FRAME_INTERVAL: Duration = Duration::from_millis(24);
/// Seconds per full clockwise revolution of the running photon beam.
const PHOTON_LAP_SECS: f32 = 2.4;
/// Fraction of total card perimeter occupied by the fading photon comet tail.
const PHOTON_TAIL_FRACTION: f32 = 0.27;
/// Seconds per smooth inhale/exhale cycle of the amber approval-waiting pulse.
const AMBER_BREATH_SECS: f32 = 2.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TabBorderAnimationKind {
    /// Clockwise luminous photon-tracing ring around a running agent tab card.
    RunningPhoton,
    /// Soft, slow-breathing warm amber perimeter glow for a blocked / approval-waiting tab card.
    BlockedAmberPulse,
}

impl TabBorderAnimationKind {
    /// Combines two optional tab-level animation states.
    /// Waiting-for-approval (`BlockedAmberPulse`) takes precedence over `RunningPhoton`.
    pub(super) fn combine(a: Option<Self>, b: Option<Self>) -> Option<Self> {
        match (a, b) {
            (Some(Self::BlockedAmberPulse), _) | (_, Some(Self::BlockedAmberPulse)) => {
                Some(Self::BlockedAmberPulse)
            }
            (Some(Self::RunningPhoton), _) | (_, Some(Self::RunningPhoton)) => {
                Some(Self::RunningPhoton)
            }
            (None, None) => None,
        }
    }
}

fn animation_epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// Transparent, 100% click-through wrapper element that renders a GPU-accelerated
/// status border overlay on top of a Vertical Tabs card without changing its layout
/// geometry or intercepting pointer events.
pub(super) struct TabStatusBorderOverlay {
    child: Box<dyn Element>,
    kind: TabBorderAnimationKind,
    corner_radius: CornerRadius,
    is_dark: bool,
    size: Option<Vector2F>,
    origin: Option<Point>,
}

impl TabStatusBorderOverlay {
    pub(super) fn new(
        child: Box<dyn Element>,
        kind: TabBorderAnimationKind,
        corner_radius: CornerRadius,
        is_dark: bool,
    ) -> Self {
        Self {
            child,
            kind,
            corner_radius,
            is_dark,
            size: None,
            origin: None,
        }
    }

    fn paint_running_photon(
        &self,
        origin: Vector2F,
        size: Vector2F,
        elapsed_secs: f32,
        ctx: &mut PaintContext,
    ) {
        let bounds = RectF::new(origin, size);
        let perimeter = RoundedRectPerimeter::new(origin, size, self.corner_radius, 0.75);
        if perimeter.total_length <= 1.0 {
            return;
        }

        let phase = (elapsed_secs / PHOTON_LAP_SECS).rem_euclid(1.0);
        let head_dist = phase * perimeter.total_length;
        let head_pt = perimeter.point_at(head_dist);

        // 1. Whisper-subtle base track border framing the running card.
        let track_color = if self.is_dark {
            ColorU::new(56, 189, 248, 34)
        } else {
            ColorU::new(14, 165, 233, 46)
        };
        ctx.scene
            .draw_rect_without_hit_recording(bounds)
            .with_border(Border::all(1.0).with_border_color(track_color))
            .with_corner_radius(self.corner_radius);

        // 2. Soft directional gradient border sheen anchored near the moving photon head.
        // Keep `start`/`end` span > sqrt(2)/2 from (0.5, 0.5) so WGSL `derive_color`
        // stays strictly within [0, 1] across the entire rectangle.
        let rel = vec2f(
            (head_pt.x() - origin.x()) / size.x().max(1.0) - 0.5,
            (head_pt.y() - origin.y()) / size.y().max(1.0) - 0.5,
        );
        let rel_len = (rel.x() * rel.x() + rel.y() * rel.y()).sqrt();
        let dir = if rel_len > 1e-4 {
            vec2f(rel.x() / rel_len, rel.y() / rel_len)
        } else {
            vec2f(1.0, 0.0)
        };
        let grad_start = vec2f(0.5 + dir.x() * 0.74, 0.5 + dir.y() * 0.74);
        let grad_end = vec2f(0.5 - dir.x() * 0.74, 0.5 - dir.y() * 0.74);
        let (sheen_start, sheen_end) = if self.is_dark {
            (ColorU::new(56, 189, 248, 128), ColorU::new(20, 184, 166, 0))
        } else {
            (ColorU::new(2, 132, 199, 138), ColorU::new(13, 148, 136, 0))
        };
        ctx.scene
            .draw_rect_without_hit_recording(bounds)
            .with_border(Border::all(1.25).with_border_fill(Fill::Gradient {
                start: grad_start,
                end: grad_end,
                start_color: sheen_start,
                end_color: sheen_end,
            }))
            .with_corner_radius(self.corner_radius);

        // 3. Continuous clockwise luminous photon head + smooth exponential comet tail.
        let tail_len = (perimeter.total_length * PHOTON_TAIL_FRACTION).clamp(28.0, 220.0);
        let steps = ((tail_len / 1.15).ceil() as usize).clamp(28, 160);
        let pill_radius = CornerRadius::with_all(Radius::Percentage(50.0));

        // Paint from tail tip toward the photon head so the bright core layers cleanly on top.
        for i in (1..=steps).rev() {
            let u = i as f32 / steps as f32;
            let dist = (head_dist - u * tail_len).rem_euclid(perimeter.total_length);
            let pt = perimeter.point_at(dist);
            let intensity = (1.0 - u).powf(1.9);
            let alpha = (intensity * if self.is_dark { 132.0 } else { 142.0 }).round() as u8;
            if alpha == 0 {
                continue;
            }
            let (r, g, b) = photon_color_rgb(u, self.is_dark);
            let radius = 0.65 + 0.75 * intensity;
            let dot_rect = RectF::new(
                vec2f(pt.x() - radius, pt.y() - radius),
                vec2f(radius * 2.0, radius * 2.0),
            );
            ctx.scene
                .draw_rect_without_hit_recording(dot_rect)
                .with_background(ColorU::new(r, g, b, alpha))
                .with_corner_radius(pill_radius);
        }

        // Crisp luminous photon head with a restrained halo glow.
        let head_radius = 1.45;
        let head_rect = RectF::new(
            vec2f(head_pt.x() - head_radius, head_pt.y() - head_radius),
            vec2f(head_radius * 2.0, head_radius * 2.0),
        );
        let (head_core, head_glow) = if self.is_dark {
            (
                ColorU::new(232, 248, 255, 245),
                ColorU::new(56, 189, 248, 150),
            )
        } else {
            (
                ColorU::new(2, 132, 199, 245),
                ColorU::new(14, 165, 233, 130),
            )
        };
        ctx.scene
            .draw_rect_without_hit_recording(head_rect)
            .with_background(head_core)
            .with_corner_radius(pill_radius)
            .with_drop_shadow(DropShadow {
                color: head_glow,
                offset: vec2f(0.0, 0.0),
                blur_radius: 5.5,
                spread_radius: 1.0,
            });
    }

    fn paint_blocked_amber_pulse(
        &self,
        origin: Vector2F,
        size: Vector2F,
        elapsed_secs: f32,
        ctx: &mut PaintContext,
    ) {
        let bounds = RectF::new(origin, size);
        // Smooth 0.0 -> 1.0 -> 0.0 slow breathing wave.
        let wave = 0.5 - 0.5 * (elapsed_secs * TAU / AMBER_BREATH_SECS).cos();

        let (tint, border_color) = if self.is_dark {
            (
                ColorU::new(245, 158, 11, (6.0 + 16.0 * wave).round() as u8),
                ColorU::new(251, 191, 36, (72.0 + 142.0 * wave).round() as u8),
            )
        } else {
            (
                ColorU::new(217, 119, 6, (8.0 + 18.0 * wave).round() as u8),
                ColorU::new(217, 119, 6, (85.0 + 140.0 * wave).round() as u8),
            )
        };

        ctx.scene
            .draw_rect_without_hit_recording(bounds)
            .with_background(tint)
            .with_border(Border::all(1.25).with_border_color(border_color))
            .with_corner_radius(self.corner_radius);
    }
}

impl Element for TabStatusBorderOverlay {
    fn layout(
        &mut self,
        constraint: SizeConstraint,
        ctx: &mut LayoutContext,
        app: &AppContext,
    ) -> Vector2F {
        let size = self.child.layout(constraint, ctx, app);
        self.size = Some(size);
        size
    }

    fn after_layout(&mut self, ctx: &mut AfterLayoutContext, app: &AppContext) {
        self.child.after_layout(ctx, app);
    }

    fn paint(&mut self, origin: Vector2F, ctx: &mut PaintContext, app: &AppContext) {
        self.origin = Some(Point::from_vec2f(origin, ctx.scene.z_index()));
        self.child.paint(origin, ctx, app);

        let Some(size) = self.size else {
            return;
        };
        if size.x() <= 2.0 || size.y() <= 2.0 {
            return;
        }

        ctx.repaint_after(ANIMATION_FRAME_INTERVAL);

        let elapsed_secs = animation_epoch().elapsed().as_secs_f32();
        ctx.scene.start_layer(ClipBounds::ActiveLayer);
        ctx.scene.set_active_layer_click_through();
        match self.kind {
            TabBorderAnimationKind::RunningPhoton => {
                self.paint_running_photon(origin, size, elapsed_secs, ctx);
            }
            TabBorderAnimationKind::BlockedAmberPulse => {
                self.paint_blocked_amber_pulse(origin, size, elapsed_secs, ctx);
            }
        }
        ctx.scene.stop_layer();
    }

    fn dispatch_event(
        &mut self,
        event: &DispatchedEvent,
        ctx: &mut EventContext,
        app: &AppContext,
    ) -> bool {
        self.child.dispatch_event(event, ctx, app)
    }

    fn size(&self) -> Option<Vector2F> {
        self.size
    }

    fn origin(&self) -> Option<Point> {
        self.origin
    }

    fn as_selectable_element(&self) -> Option<&dyn SelectableElement> {
        self.child.as_selectable_element()
    }

    #[cfg(any(test, feature = "test-util"))]
    fn debug_text_content(&self) -> Option<String> {
        self.child.debug_text_content()
    }

    #[cfg(any(test, feature = "test-util"))]
    fn debug_child_view_ids(&self) -> Vec<warpui::EntityId> {
        self.child.debug_child_view_ids()
    }
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

/// 3-stop smooth color ramp from photon head (`u = 0.0`) to comet tail tip (`u = 1.0`).
fn photon_color_rgb(u: f32, is_dark: bool) -> (u8, u8, u8) {
    let (core, mid, tail) = if is_dark {
        ((232, 248, 255), (56, 189, 248), (20, 184, 166))
    } else {
        ((2, 132, 199), (14, 165, 233), (13, 148, 136))
    };
    const PIVOT: f32 = 0.24;
    if u <= PIVOT {
        let t = u / PIVOT;
        (
            lerp_u8(core.0, mid.0, t),
            lerp_u8(core.1, mid.1, t),
            lerp_u8(core.2, mid.2, t),
        )
    } else {
        let t = (u - PIVOT) / (1.0 - PIVOT);
        (
            lerp_u8(mid.0, tail.0, t),
            lerp_u8(mid.1, tail.1, t),
            lerp_u8(mid.2, tail.2, t),
        )
    }
}

fn resolve_radius(radius: Radius, min_dim: f32, inset: f32) -> f32 {
    let raw = match radius {
        Radius::Pixels(px) => px,
        Radius::Percentage(pct) => min_dim * (pct / 100.0),
    };
    (raw - inset).clamp(0.0, min_dim * 0.5)
}

/// Clockwise arc-length parameterization of a rounded rectangle with independent corner radii.
struct RoundedRectPerimeter {
    x0: f32,
    y0: f32,
    w: f32,
    h: f32,
    r_tl: f32,
    r_tr: f32,
    r_br: f32,
    r_bl: f32,
    top_len: f32,
    tr_arc: f32,
    right_len: f32,
    br_arc: f32,
    bottom_len: f32,
    bl_arc: f32,
    left_len: f32,
    total_length: f32,
}

impl RoundedRectPerimeter {
    fn new(origin: Vector2F, size: Vector2F, corner_radius: CornerRadius, inset: f32) -> Self {
        let x0 = origin.x() + inset;
        let y0 = origin.y() + inset;
        let w = (size.x() - 2.0 * inset).max(0.0);
        let h = (size.y() - 2.0 * inset).max(0.0);
        let min_dim = w.min(h);

        let r_tl = resolve_radius(corner_radius.get_top_left(), min_dim, inset);
        let r_tr = resolve_radius(corner_radius.get_top_right(), min_dim, inset);
        let r_br = resolve_radius(corner_radius.get_bottom_right(), min_dim, inset);
        let r_bl = resolve_radius(corner_radius.get_bottom_left(), min_dim, inset);

        let top_len = (w - r_tl - r_tr).max(0.0);
        let tr_arc = FRAC_PI_2 * r_tr;
        let right_len = (h - r_tr - r_br).max(0.0);
        let br_arc = FRAC_PI_2 * r_br;
        let bottom_len = (w - r_br - r_bl).max(0.0);
        let bl_arc = FRAC_PI_2 * r_bl;
        let left_len = (h - r_bl - r_tl).max(0.0);
        let tl_arc = FRAC_PI_2 * r_tl;

        let total_length =
            top_len + tr_arc + right_len + br_arc + bottom_len + bl_arc + left_len + tl_arc;

        Self {
            x0,
            y0,
            w,
            h,
            r_tl,
            r_tr,
            r_br,
            r_bl,
            top_len,
            tr_arc,
            right_len,
            br_arc,
            bottom_len,
            bl_arc,
            left_len,
            total_length,
        }
    }

    /// Evaluates the exact clockwise perimeter point at arc distance `s` from the
    /// start of the top straight edge (`x0 + r_tl, y0`).
    fn point_at(&self, s: f32) -> Vector2F {
        if self.total_length <= 0.0 {
            return vec2f(self.x0, self.y0);
        }
        let mut d = s.rem_euclid(self.total_length);

        // 1. Top edge (left -> right)
        if d <= self.top_len {
            return vec2f(self.x0 + self.r_tl + d, self.y0);
        }
        d -= self.top_len;

        // 2. Top-right arc (-pi/2 -> 0)
        if d <= self.tr_arc && self.r_tr > 0.0 {
            let angle = -FRAC_PI_2 + d / self.r_tr;
            let cx = self.x0 + self.w - self.r_tr;
            let cy = self.y0 + self.r_tr;
            return vec2f(cx + self.r_tr * angle.cos(), cy + self.r_tr * angle.sin());
        }
        d -= self.tr_arc;

        // 3. Right edge (top -> bottom)
        if d <= self.right_len {
            return vec2f(self.x0 + self.w, self.y0 + self.r_tr + d);
        }
        d -= self.right_len;

        // 4. Bottom-right arc (0 -> pi/2)
        if d <= self.br_arc && self.r_br > 0.0 {
            let angle = d / self.r_br;
            let cx = self.x0 + self.w - self.r_br;
            let cy = self.y0 + self.h - self.r_br;
            return vec2f(cx + self.r_br * angle.cos(), cy + self.r_br * angle.sin());
        }
        d -= self.br_arc;

        // 5. Bottom edge (right -> left)
        if d <= self.bottom_len {
            return vec2f(self.x0 + self.w - self.r_br - d, self.y0 + self.h);
        }
        d -= self.bottom_len;

        // 6. Bottom-left arc (pi/2 -> pi)
        if d <= self.bl_arc && self.r_bl > 0.0 {
            let angle = FRAC_PI_2 + d / self.r_bl;
            let cx = self.x0 + self.r_bl;
            let cy = self.y0 + self.h - self.r_bl;
            return vec2f(cx + self.r_bl * angle.cos(), cy + self.r_bl * angle.sin());
        }
        d -= self.bl_arc;

        // 7. Left edge (bottom -> top)
        if d <= self.left_len {
            return vec2f(self.x0, self.y0 + self.h - self.r_bl - d);
        }
        d -= self.left_len;

        // 8. Top-left arc (pi -> 3*pi/2)
        if self.r_tl > 0.0 {
            let angle = PI + (d / self.r_tl).min(FRAC_PI_2);
            let cx = self.x0 + self.r_tl;
            let cy = self.y0 + self.r_tl;
            return vec2f(cx + self.r_tl * angle.cos(), cy + self.r_tl * angle.sin());
        }

        vec2f(self.x0 + self.r_tl, self.y0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perimeter_walks_clockwise_and_closes_seamlessly() {
        let p = RoundedRectPerimeter::new(
            vec2f(10.0, 20.0),
            vec2f(200.0, 50.0),
            CornerRadius::with_all(Radius::Pixels(6.0)),
            1.0,
        );
        // Inset by 1.0 -> w=198, h=48, r=5 at all 4 corners
        let start = p.point_at(0.0);
        let end = p.point_at(p.total_length);
        assert!((start.x() - 16.0).abs() < 1e-3);
        assert!((start.y() - 21.0).abs() < 1e-3);
        assert!((start.x() - end.x()).abs() < 1e-3);
        assert!((start.y() - end.y()).abs() < 1e-3);

        // Midpoint of top edge moves right
        let top_mid = p.point_at(p.top_len * 0.5);
        assert!((top_mid.y() - 21.0).abs() < 1e-3);
        assert!(top_mid.x() > start.x());

        // Midpoint of right edge moves down at x = 11 + 198 = 209
        let right_mid = p.point_at(p.top_len + p.tr_arc + p.right_len * 0.5);
        assert!((right_mid.x() - 209.0).abs() < 1e-3);
        assert!(right_mid.y() > 26.0 && right_mid.y() < 64.0);

        // Midpoint of bottom edge is at y = 21 + 48 = 69
        let bottom_mid = p.point_at(
            p.top_len + p.tr_arc + p.right_len + p.br_arc + p.bottom_len * 0.5,
        );
        assert!((bottom_mid.y() - 69.0).abs() < 1e-3);

        // Midpoint of left edge is at x = 11
        let left_mid = p.point_at(
            p.top_len
                + p.tr_arc
                + p.right_len
                + p.br_arc
                + p.bottom_len
                + p.bl_arc
                + p.left_len * 0.5,
        );
        assert!((left_mid.x() - 11.0).abs() < 1e-3);
    }

    #[test]
    fn blocked_animation_takes_priority_over_running() {
        assert_eq!(
            TabBorderAnimationKind::combine(
                Some(TabBorderAnimationKind::RunningPhoton),
                Some(TabBorderAnimationKind::BlockedAmberPulse),
            ),
            Some(TabBorderAnimationKind::BlockedAmberPulse)
        );
        assert_eq!(
            TabBorderAnimationKind::combine(
                None,
                Some(TabBorderAnimationKind::RunningPhoton),
            ),
            Some(TabBorderAnimationKind::RunningPhoton)
        );
        assert_eq!(TabBorderAnimationKind::combine(None, None), None);
    }
}
