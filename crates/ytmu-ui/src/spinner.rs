use std::{f32::consts::TAU, time::Duration};

use gpui_kit::{
    Animation, AnimationExt, App, Bounds, IntoElement, PathBuilder, Pixels, RenderOnce, Window,
    canvas, component::animation::cubic_bezier, div, point, prelude::*, px,
};

use crate::theme;

/// The arc grows for this long, then shrinks for as long.
const HALF_CYCLE: Duration = Duration::from_micros(666_500);
/// After 40 half cycles the whole spinner has also made 17 turns of its own
/// (1568 ms each), so the animation can repeat without a jump.
const HALF_CYCLES: f32 = 40.;
const TURNS: f32 = 17.;

const SHORTEST: f32 = 10.;
const LONGEST: f32 = 280.;
/// How far the arc moves on in each half cycle, besides the turns.
const STEP: f32 = 135.;

/// YouTube Music's loading indicator: an arc that turns while it grows and
/// shrinks. Timings and angles are those of their `paper-spinner-lite`.
#[derive(IntoElement)]
pub struct Spinner {
    size: Pixels,
    stroke: Pixels,
}

impl Spinner {
    /// For a whole page.
    pub fn page() -> Self {
        Self::new(px(28.), px(3.))
    }

    /// For the artwork of a track row.
    pub fn row() -> Self {
        Self::new(px(24.), px(2.))
    }

    /// For the play button.
    pub fn player_bar() -> Self {
        Self::new(px(16.), px(3.))
    }

    fn new(size: Pixels, stroke: Pixels) -> Self {
        Self { size, stroke }
    }
}

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Self { size, stroke } = self;
        let ease = cubic_bezier(0.4, 0., 0.2, 1.);

        div().size(size).flex_none().with_animation(
            "spinner",
            Animation::new(HALF_CYCLE.mul_f32(HALF_CYCLES)).repeat(),
            move |spinner, progress| {
                let arc = Arc::at(progress, &ease);
                spinner.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| arc.paint(bounds, stroke, window),
                    )
                    .size_full(),
                )
            },
        )
    }
}

/// Part of a circle, in degrees clockwise from the top.
#[derive(Debug, Clone, Copy)]
struct Arc {
    start: f32,
    length: f32,
}

impl Arc {
    /// The arc at a point in the animation, from 0 to 1.
    fn at(progress: f32, ease: impl Fn(f32) -> f32) -> Self {
        let half_cycles = progress * HALF_CYCLES;
        let eased = ease(half_cycles.fract());
        let growing = half_cycles as u32 % 2 == 0;

        let open = if growing { eased } else { 1. - eased };
        let length = SHORTEST + (LONGEST - SHORTEST) * open;
        let middle = progress * TURNS * 360. + (half_cycles.floor() + eased) * STEP;
        Self {
            start: middle - length / 2.,
            length,
        }
    }

    fn paint(self, bounds: Bounds<Pixels>, stroke: Pixels, window: &mut Window) {
        let radius = (bounds.size.width - stroke) / 2.;
        let center = bounds.center();
        let on_circle = |degrees: f32| {
            let (sin, cos) = (degrees / 360. * TAU).sin_cos();
            point(center.x + radius * sin, center.y - radius * cos)
        };

        let mut path = PathBuilder::stroke(stroke);
        path.move_to(on_circle(self.start));
        path.arc_to(
            point(radius, radius),
            px(0.),
            self.length > 180.,
            true,
            on_circle(self.start + self.length),
        );
        if let Ok(path) = path.build() {
            window.paint_path(path, theme::muted_text());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arc(half_cycles: f32) -> Arc {
        Arc::at(half_cycles / HALF_CYCLES, |time| time)
    }

    #[test]
    fn grows_then_shrinks() {
        assert!((arc(0.).length - SHORTEST).abs() < 0.1);
        assert!((arc(0.5).length - 145.).abs() < 0.1);
        assert!((arc(1.).length - LONGEST).abs() < 0.1);
        assert!((arc(1.5).length - 145.).abs() < 0.1);
    }

    #[test]
    fn repeats_without_a_jump() {
        let (first, last) = (Arc::at(0., |time| time), Arc::at(1., |time| time));

        assert!((first.length - last.length).abs() < 0.1);
        let moved = (last.start - first.start).rem_euclid(360.);
        assert!(moved.min(360. - moved) < 0.1, "moved by {moved} degrees");
    }
}
