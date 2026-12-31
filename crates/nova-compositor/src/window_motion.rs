//! Shared window presentation: temporary offsets affect rendering and hit testing.
use crate::{minimize, protocol::App};
use nova_motion::{Sample, Spring, SpringConfig};
use smithay::{
    backend::renderer::{
        element::{
            surface::WaylandSurfaceRenderElement,
            utils::{Relocate, RelocateRenderElement, RescaleRenderElement},
            AsRenderElements,
        },
        ImportAll, Renderer, Texture,
    },
    desktop::{Window, WindowSurfaceType},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point},
};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

const OPEN_TRAVEL: i32 = 12;
const OPEN_LIMIT: Duration = Duration::from_millis(250);

#[derive(Clone, Copy)]
struct Opening {
    spring: Spring,
    deadline: Duration,
    offset: i32,
}

type WindowMotion = Cell<Option<Opening>>;
pub type WindowElement<R> =
    RelocateRenderElement<RescaleRenderElement<WaylandSurfaceRenderElement<R>>>;

fn offset(window: &Window) -> i32 {
    window
        .user_data()
        .get::<WindowMotion>()
        .and_then(Cell::get)
        .map_or(0, |opening| opening.offset)
}

impl App {
    pub fn start_opening(&self, window: &Window) {
        if self.reduced_motion {
            return;
        }
        let now = self.motion_epoch.elapsed();
        // A critically damped spring brings the short translation to rest without bounce.
        let Ok(config) = SpringConfig::new(1., 900., 60.) else {
            return;
        };
        let Ok(spring) = Spring::new(
            config,
            Sample {
                value: f64::from(OPEN_TRAVEL),
                velocity: 0.,
            },
            0.,
            now,
        ) else {
            return;
        };
        window
            .user_data()
            .get_or_insert(WindowMotion::default)
            .set(Some(Opening {
                spring,
                deadline: now + OPEN_LIMIT,
                offset: OPEN_TRAVEL,
            }));
    }

    pub fn motion_deadline(&self) -> Option<Instant> {
        self.space
            .elements()
            .any(|window| offset(window) != 0 || minimize::running(window))
            .then_some(self.next_motion_frame)
    }

    pub fn sample_motion(&mut self, interval: Duration) {
        let now = Instant::now();
        self.next_motion_frame = now + interval;
        let elapsed = now.saturating_duration_since(self.motion_epoch);
        for window in self.space.elements() {
            minimize::sample(window, elapsed);
        }
        for state in self
            .space
            .elements()
            .filter_map(|window| window.user_data().get::<WindowMotion>())
        {
            let Some(mut opening) = state.get() else {
                continue;
            };
            let previous = opening.offset;
            opening.offset = opening.spring.sample(elapsed).value.round() as i32;
            if elapsed >= opening.deadline {
                opening.offset = 0;
            }
            if self.trace_frames && previous != opening.offset {
                eprintln!("nova-opening offset={}", opening.offset);
            }
            state.set((opening.offset != 0).then_some(opening));
        }
    }

    pub fn stop_opening_at_current_position(&mut self, window: &Window) {
        let Some(state) = window.user_data().get::<WindowMotion>() else {
            return;
        };
        let Some(opening) = state.take() else { return };
        if let Some(location) = self.space.element_location(window) {
            self.space.map_element(
                window.clone(),
                location + Point::from((0, opening.offset)),
                false,
            );
        }
    }

    fn visual_origin(&self, window: &Window) -> Option<Point<i32, Logical>> {
        self.space
            .element_location(window)
            .map(|location| location - window.geometry().loc + Point::from((0, offset(window))))
    }

    pub fn visual_surface_under(
        &self,
        location: Point<f64, Logical>,
    ) -> Option<(&Window, WlSurface, Point<f64, Logical>)> {
        if self.shelf_window_at(location).is_some() {
            return None;
        }
        self.space.elements().rev().find_map(|window| {
            if minimize::state(window).is_some() {
                // Transitioning snapshots do not take pointer focus away
                // from the workspace. Restored clients regain keyboard focus immediately.
                return None;
            }
            let origin = self.visual_origin(window)?;
            let (surface, offset) =
                window.surface_under(location - origin.to_f64(), WindowSurfaceType::ALL)?;
            Some((window, surface, (origin + offset).to_f64()))
        })
    }

    pub fn window_elements<R>(&self, renderer: &mut R) -> Vec<WindowElement<R>>
    where
        R: Renderer + ImportAll,
        R::TextureId: Clone + Texture + 'static,
    {
        self.space
            .elements()
            .rev()
            .filter_map(|window| {
                let transition = minimize::state(window);
                if transition.is_some_and(|state| state.hidden && !minimize::running(window)) {
                    return None;
                }
                let logical_origin = self.visual_origin(window)?;
                let origin = logical_origin.to_physical(1);
                let (scale, offset) = transition.map_or((1., Point::from((0, 0))), |state| {
                    let scale = 1. - 0.82 * state.progress;
                    let bbox = window.geometry();
                    let center = bbox.loc.to_f64()
                        + Point::from((f64::from(bbox.size.w) / 2., f64::from(bbox.size.h) / 2.));
                    let delta = state.target.to_f64() - logical_origin.to_f64() - center;
                    let offset = delta.upscale(state.progress) + center.upscale(1. - scale);
                    (scale, offset.to_i32_round().to_physical(1))
                });
                Some((window, origin, scale, offset))
            })
            .flat_map(|(window, origin, scale, offset)| {
                window
                    .render_elements::<WaylandSurfaceRenderElement<R>>(
                        renderer,
                        origin,
                        1.0.into(),
                        1.,
                    )
                    .into_iter()
                    .map(move |surface| {
                        let scaled = RescaleRenderElement::from_element(surface, origin, scale);
                        RelocateRenderElement::from_element(scaled, offset, Relocate::Relative)
                    })
            })
            .collect()
    }
}
