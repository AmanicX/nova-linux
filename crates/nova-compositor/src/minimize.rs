//! Shared minimize/restore policy. The shell can supply a destination without
//! selecting animation parameters or taking ownership of the window.
use crate::protocol::App;
use nova_motion::{Sample, Spring, SpringConfig};
use smithay::{
    desktop::Window,
    utils::{Logical, Point, Serial},
    wayland::shell::xdg::ToplevelSurface,
};
use std::{cell::Cell, time::Duration};

#[derive(Clone, Copy)]
pub struct Minimize {
    pub target: Point<i32, Logical>,
    pub progress: f64,
    pub hidden: bool,
    animation: Option<Spring>,
    started: Duration,
}

type State = Cell<Option<Minimize>>;

pub fn state(window: &Window) -> Option<Minimize> {
    window.user_data().get::<State>().and_then(Cell::get)
}

fn spring(progress: f64, target: f64, now: Duration) -> Option<Spring> {
    Spring::new(
        SpringConfig::new(1., 1156., 68.).ok()?,
        Sample {
            value: progress,
            velocity: 0.,
        },
        target,
        now,
    )
    .ok()
}

pub fn running(window: &Window) -> bool {
    state(window).is_some_and(|state| state.animation.is_some())
}

pub fn sample(window: &Window, now: Duration) {
    let Some(cell) = window.user_data().get::<State>() else {
        return;
    };
    let Some(mut state) = cell.get() else { return };
    let Some(animation) = state.animation else {
        return;
    };
    let target = f64::from(u8::from(state.hidden));
    let progress = animation.sample(now).value.clamp(0., 1.);
    if (progress - target).abs() <= 0.004
        || now.saturating_sub(state.started) >= Duration::from_millis(280)
    {
        state.progress = target;
        state.animation = None;
        cell.set(state.hidden.then_some(state));
    } else {
        state.progress = progress;
        cell.set(Some(state));
    }
}

impl App {
    pub fn minimize_toplevel(&mut self, top: &ToplevelSurface, serial: Serial) {
        let Some(window) = self
            .space
            .elements()
            .find(|window| window.toplevel() == Some(top))
            .cloned()
        else {
            return;
        };
        let previous = state(&window);
        if previous.is_some_and(|state| state.hidden) {
            return;
        }
        let Some(mode) = self.output.current_mode() else {
            return;
        };
        let now = self.motion_epoch.elapsed();
        let target = previous
            .map(|state| state.target)
            .or_else(|| self.shelf.target(&window, mode.size.to_logical(1)))
            .unwrap_or_else(|| (mode.size.w / 2, mode.size.h).into());
        let progress = previous.map_or(0., |state| state.progress);
        let animation = (!self.reduced_motion)
            .then(|| {
                previous
                    .and_then(|state| state.animation)
                    .and_then(|mut spring| {
                        spring.retarget(now, 1.).ok()?;
                        Some(spring)
                    })
                    .or_else(|| spring(progress, 1., now))
            })
            .flatten();
        self.stop_opening_at_current_position(&window);
        self.end_drag();
        window
            .user_data()
            .get_or_insert(State::default)
            .set(Some(Minimize {
                target,
                progress: if animation.is_some() { progress } else { 1. },
                hidden: true,
                animation,
                started: now,
            }));
        if self.keyboard.current_focus().as_ref() == Some(top.wl_surface()) {
            let next = self
                .space
                .elements()
                .rev()
                .find(|candidate| state(candidate).is_none())
                .cloned();
            self.focus_window(next.as_ref(), serial);
        }
        self.refresh_pointer_focus(serial, 0);
        self.dirty = true;
    }

    pub fn restore_last_minimized(&mut self, serial: Serial) {
        let next = self
            .space
            .elements()
            .filter_map(|window| {
                let state = state(window)?;
                state.hidden.then(|| (window.clone(), state))
            })
            .max_by_key(|(_, state)| state.started);
        if let Some((window, _)) = next {
            self.restore_window(&window, serial);
        }
    }

    pub fn restore_window(&mut self, window: &Window, serial: Serial) {
        let Some(mut state) = state(window).filter(|state| state.hidden) else {
            return;
        };
        if state.animation.is_none() {
            if let Some(mode) = self.output.current_mode() {
                state.target = self
                    .shelf
                    .target(window, mode.size.to_logical(1))
                    .unwrap_or_else(|| (mode.size.w / 2, mode.size.h).into());
            }
        }
        let now = self.motion_epoch.elapsed();
        state.animation = if self.reduced_motion {
            None
        } else {
            state
                .animation
                .and_then(|mut animation| {
                    animation.retarget(now, 0.).ok()?;
                    Some(animation)
                })
                .or_else(|| spring(state.progress, 0., now))
        };
        state.hidden = false;
        state.started = now;
        window
            .user_data()
            .get_or_insert(State::default)
            .set(state.animation.is_some().then_some(state));
        self.focus_window(Some(window), serial);
        self.dirty = true;
    }
}
