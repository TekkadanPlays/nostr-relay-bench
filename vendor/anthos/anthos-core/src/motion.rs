//! Motion tokens shared by every animated component.
//!
//! Rule: animations must only re-run prepaint/paint (`with_animation`,
//! `request_animation_frame` inside an element). Never notify a view per frame.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static REDUCED_MOTION: AtomicBool = AtomicBool::new(false);

/// Globally collapse animation durations to zero (accessibility setting).
pub fn set_reduced_motion(reduced: bool) {
    REDUCED_MOTION.store(reduced, Ordering::Relaxed);
}

pub fn reduced_motion() -> bool {
    REDUCED_MOTION.load(Ordering::Relaxed)
}

fn scaled(ms: u64) -> Duration {
    if reduced_motion() { Duration::from_millis(1) } else { Duration::from_millis(ms) }
}

/// Hover / color transitions.
pub fn fast() -> Duration {
    scaled(100)
}
/// `animate-in fade-in-0 zoom-in-95` (popover, select, menus, tooltip).
pub fn normal() -> Duration {
    scaled(150)
}
/// Switch thumb + track glide (`shadcn/ui` v4 `transition-all` ~175ms).
pub fn switch_toggle() -> Duration {
    scaled(175)
}
/// Dialog / sheet `duration-200`.
pub fn dialog() -> Duration {
    scaled(200)
}
/// Accordion / collapsible height.
pub fn collapse() -> Duration {
    scaled(200)
}
/// Sheet / drawer slide (`duration-300` open).
pub fn slide() -> Duration {
    scaled(300)
}

/// Cubic ease-out, `1 - (1 - t)^3`.
pub fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

/// Smooth cubic ease-in-out matching Tailwind `cubic-bezier(0.4, 0, 0.2, 1)` feel.
pub fn ease_in_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        let inv = -2.0 * x + 2.0;
        1.0 - (inv * inv * inv) * 0.5
    }
}

fn solve_cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let ax = 3.0 * x1 - 3.0 * x2 + 1.0;
    let bx = 3.0 * x2 - 6.0 * x1;
    let cx = 3.0 * x1;
    let mut u = x;
    for _ in 0..5 {
        let px = ((ax * u + bx) * u + cx) * u - x;
        let dx = (3.0 * ax * u + 2.0 * bx) * u + cx;
        if dx.abs() < 1e-5 {
            break;
        }
        u = (u - px / dx).clamp(0.0, 1.0);
    }
    let ay = 3.0 * y1 - 3.0 * y2 + 1.0;
    let by = 3.0 * y2 - 6.0 * y1;
    let cy = 3.0 * y1;
    (((ay * u + by) * u + cy) * u).clamp(0.0, 1.2)
}

/// Material Design 3 `EmphasizedDecelerate` (`cubic-bezier(0.05, 0.7, 0.1, 1.0)`).
pub fn emphasized_decelerate(t: f32) -> f32 {
    solve_cubic_bezier(0.05, 0.7, 0.1, 1.0, t)
}

/// Material Design 3 `EmphasizedAccelerate` (`cubic-bezier(0.3, 0.0, 0.8, 0.15)`).
pub fn emphasized_accelerate(t: f32) -> f32 {
    solve_cubic_bezier(0.3, 0.0, 0.8, 0.15, t)
}

/// One-dimensional analytical spring state (`position` + instantaneous `velocity`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SpringState1D {
    pub position: f32,
    pub velocity: f32,
}

/// Closed-form damped harmonic oscillator for velocity-continuous mobile drawers & sheets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringPhysics {
    /// Undamped angular frequency (rad/s).
    pub angular_freq: f32,
    /// Damping ratio (`1.0` = critically damped zero-overshoot, `< 1.0` = underdamped).
    pub damping_ratio: f32,
}

impl Default for SpringPhysics {
    fn default() -> Self {
        Self::drawer()
    }
}

impl SpringPhysics {
    pub const fn new(angular_freq: f32, damping_ratio: f32) -> Self {
        Self {
            angular_freq,
            damping_ratio,
        }
    }

    /// Snappy, zero-overshoot critically damped spring tuned for M3 navigation drawers.
    pub const fn drawer() -> Self {
        Self::new(28.0, 1.0)
    }

    /// Critically damped spring tuned for M3 bottom sheets and action panels.
    pub const fn sheet() -> Self {
        Self::new(26.0, 1.0)
    }

    /// Advances `(position, velocity)` toward `target` by `dt_secs`, returning `(next_state, settled)`.
    pub fn step(&self, state: SpringState1D, target: f32, dt_secs: f32) -> (SpringState1D, bool) {
        let omega = self.angular_freq.max(1.0);
        let zeta = self.damping_ratio.clamp(0.1, 4.0);
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            let settled = (state.position - target).abs() < 0.001 && state.velocity.abs() < 0.005;
            return (
                if settled {
                    SpringState1D {
                        position: target,
                        velocity: 0.0,
                    }
                } else {
                    state
                },
                settled,
            );
        }

        let dt = dt_secs.clamp(0.0, 0.1);
        let x0 = state.position - target;
        let v0 = state.velocity;

        let (pos, vel) = if (zeta - 1.0).abs() < 1e-4 {
            let exp = (-omega * dt).exp();
            let c = v0 + omega * x0;
            (
                target + exp * (x0 + c * dt),
                exp * (v0 - omega * c * dt),
            )
        } else if zeta < 1.0 {
            let omega_d = omega * (1.0 - zeta * zeta).sqrt();
            let exp = (-zeta * omega * dt).exp();
            let a = x0;
            let b = (zeta * omega * x0 + v0) / omega_d;
            let (sin_d, cos_d) = (omega_d * dt).sin_cos();
            (
                target + exp * (a * cos_d + b * sin_d),
                exp * ((b * omega_d - zeta * omega * a) * cos_d
                    - (a * omega_d + zeta * omega * b) * sin_d),
            )
        } else {
            let s = (zeta * zeta - 1.0).sqrt();
            let r1 = -omega * (zeta - s);
            let r2 = -omega * (zeta + s);
            let c2 = (v0 - r1 * x0) / (r2 - r1);
            let c1 = x0 - c2;
            let e1 = (r1 * dt).exp();
            let e2 = (r2 * dt).exp();
            (target + c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
        };

        let settled = (pos - target).abs() < 0.001 && vel.abs() < 0.005;
        if settled {
            (
                SpringState1D {
                    position: target,
                    velocity: 0.0,
                },
                true,
            )
        } else {
            (
                SpringState1D {
                    position: pos,
                    velocity: vel,
                },
                false,
            )
        }
    }
}

/// Linear interpolation helper.
pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// Interpolate two [`gpui::Hsla`] colors in RGBA space so neutral-to-chromatic transitions
/// never sweep across unrelated rainbow hues.
pub fn lerp_color(from: gpui::Hsla, to: gpui::Hsla, t: f32) -> gpui::Hsla {
    let k = t.clamp(0.0, 1.0);
    let a = gpui::Rgba::from(from);
    let b = gpui::Rgba::from(to);
    gpui::Rgba {
        r: lerp(a.r, b.r, k),
        g: lerp(a.g, b.g, k),
        b: lerp(a.b, b.b, k),
        a: lerp(a.a, b.a, k),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_physics_critically_damped_preserves_velocity_and_settles() {
        let spring = SpringPhysics::drawer();
        let mut st = SpringState1D {
            position: 0.0,
            velocity: 0.0,
        };
        for _ in 0..40 {
            let (next, settled) = spring.step(st, 1.0, 1.0 / 120.0);
            assert!(
                next.position <= 1.0005,
                "critically damped spring must not overshoot 1.0, got {}",
                next.position
            );
            st = next;
            if settled {
                break;
            }
        }
        assert!(st.position > 0.99);

        // Positive release velocity carries momentum forward on step 1.
        let (kicked, _) = spring.step(
            SpringState1D {
                position: 0.2,
                velocity: 6.0,
            },
            1.0,
            1.0 / 60.0,
        );
        assert!(kicked.position > 0.25);

        let decel = emphasized_decelerate(0.2);
        assert!(decel > 0.5 && decel <= 1.0);
    }
}
