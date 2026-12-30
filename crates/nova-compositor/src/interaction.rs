//! Xdg client-initiated window operations, authorized by the seat's live grab.
use crate::protocol::App;
use smithay::{
    backend::input::ButtonState,
    desktop::Window,
    input::Seat,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel::{ResizeEdge, State},
        wayland_server::protocol::wl_seat::WlSeat,
    },
    utils::{Logical, Point, Rectangle, Serial, Size},
    wayland::{
        compositor::{get_parent, with_states},
        shell::xdg::{SurfaceCachedState, ToplevelSurface, XdgToplevelSurfaceData},
    },
};
use std::cell::Cell;

type Bounds = Rectangle<i32, Logical>;
type Extent = Size<i32, Logical>;

#[derive(Clone, Copy)]
struct Resize {
    original: Bounds,
    edge: ResizeEdge,
    finished: Option<Serial>,
}

impl Resize {
    fn direction(self) -> (i32, i32) {
        use ResizeEdge::*;
        match self.edge {
            TopLeft => (-1, -1),
            Top => (0, -1),
            TopRight => (1, -1),
            Left => (-1, 0),
            Right => (1, 0),
            BottomLeft => (-1, 1),
            Bottom => (0, 1),
            BottomRight => (1, 1),
            _ => (0, 0),
        }
    }

    fn size(self, delta: Point<i32, Logical>, min: Extent, max: Extent) -> Extent {
        fn constrained(value: i32, min: i32, max: i32) -> i32 {
            let min = min.max(1);
            value.clamp(min, if max <= 0 { i32::MAX } else { max.max(min) })
        }
        let (x, y) = self.direction();
        (
            constrained(
                self.original
                    .size
                    .w
                    .saturating_add(delta.x.saturating_mul(x)),
                min.w,
                max.w,
            ),
            constrained(
                self.original
                    .size
                    .h
                    .saturating_add(delta.y.saturating_mul(y)),
                min.h,
                max.h,
            ),
        )
            .into()
    }

    fn origin(self, committed: Extent) -> Point<i32, Logical> {
        let (x, y) = self.direction();
        let mut location = self.original.loc;
        if x < 0 {
            location.x = location
                .x
                .saturating_add(self.original.size.w - committed.w);
        }
        if y < 0 {
            location.y = location
                .y
                .saturating_add(self.original.size.h - committed.h);
        }
        location
    }
}

type Anchor = Cell<Option<Resize>>;

pub struct Drag {
    window: Window,
    button: u32,
    pointer_origin: Point<f64, Logical>,
    original: Bounds,
    resize: Option<Resize>,
}

impl App {
    pub fn begin_drag(
        &mut self,
        top: ToplevelSurface,
        seat: WlSeat,
        serial: Serial,
        edge: Option<ResizeEdge>,
    ) {
        let pointer = Seat::<Self>::from_resource(&seat).and_then(|seat| seat.get_pointer());
        if self.drag.is_some()
            || pointer.as_ref() != Some(&self.pointer)
            || !self.pointer.has_grab(serial)
            || edge == Some(ResizeEdge::None)
        {
            return;
        }
        let Some(grab) = self.pointer.grab_start_data() else {
            return;
        };
        let Some((mut root, _)) = grab.focus else {
            return;
        };
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if &root != top.wl_surface() {
            return;
        }
        let Some(window) = self
            .space
            .elements()
            .find(|w| w.toplevel() == Some(&top))
            .cloned()
        else {
            return;
        };
        let Some(original) = self.space.element_geometry(&window) else {
            return;
        };
        let resize = edge.map(|edge| Resize {
            original,
            edge,
            finished: None,
        });
        window
            .user_data()
            .get_or_insert(Anchor::default)
            .set(resize);
        if resize.is_some() {
            top.with_pending_state(|s| s.states.set(State::Resizing));
            top.send_pending_configure();
        }
        self.drag = Some(Drag {
            window,
            button: grab.button,
            pointer_origin: grab.location,
            original,
            resize,
        });
    }

    pub fn drag_motion(&mut self, point: Point<f64, Logical>) -> bool {
        let Some(drag) = &self.drag else { return false };
        if self.space.element_location(&drag.window).is_none() {
            self.drag = None;
            return false;
        }
        let delta = (point - drag.pointer_origin).to_i32_round();
        if let Some(resize) = drag.resize {
            if let Some(top) = drag.window.toplevel() {
                let size = with_states(top.wl_surface(), |s| {
                    let mut cached = s.cached_state.get::<SurfaceCachedState>();
                    let state = cached.current();
                    resize.size(delta, state.min_size, state.max_size)
                });
                top.with_pending_state(|s| s.size = Some(size));
                top.send_pending_configure();
            }
        } else {
            self.space
                .map_element(drag.window.clone(), drag.original.loc + delta, false);
            self.dirty = true;
        }
        true
    }

    pub fn drag_button(&mut self, button: u32, state: ButtonState) {
        if state == ButtonState::Released
            && self.drag.as_ref().is_some_and(|drag| drag.button == button)
        {
            self.end_drag();
        }
    }

    pub fn end_drag(&mut self) {
        let Some(drag) = self.drag.take() else { return };
        if let (Some(mut resize), Some(top)) = (drag.resize, drag.window.toplevel()) {
            if top.alive() {
                top.with_pending_state(|s| s.states.unset(State::Resizing));
                resize.finished = Some(top.send_configure());
                drag.window
                    .user_data()
                    .get_or_insert(Anchor::default)
                    .set(Some(resize));
            }
        }
    }

    pub fn apply_resize_commit(&mut self, window: &Window) {
        let Some(anchor) = window.user_data().get::<Anchor>() else {
            return;
        };
        let Some(resize) = anchor.get() else { return };
        // Anchor the opposite edge to the size the client actually committed.
        let origin = resize.origin(window.geometry().size);
        if self.space.element_location(window) != Some(origin) {
            self.space.map_element(window.clone(), origin, false);
        }
        if let (Some(end), Some(top)) = (resize.finished, window.toplevel()) {
            let serial = with_states(top.wl_surface(), |s| {
                s.data_map
                    .get::<XdgToplevelSurfaceData>()
                    .and_then(|data| data.lock().ok()?.current_serial)
            });
            if serial.is_some_and(|serial| serial >= end) {
                anchor.set(None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn top_left_uses_constraints_and_anchors_the_committed_size() {
        let resize = Resize {
            original: Bounds::new((100, 100).into(), (200, 150).into()),
            edge: ResizeEdge::TopLeft,
            finished: None,
        };
        assert_eq!(
            resize.size((300, -500).into(), (75, 0).into(), (0, 400).into()),
            (75, 400).into()
        );
        assert_eq!(resize.origin((80, 390).into()), (220, -140).into());
    }

    #[test]
    fn every_edge_keeps_the_opposite_edge_fixed() {
        use ResizeEdge::*;
        for edge in [
            Top,
            TopLeft,
            Left,
            BottomLeft,
            Bottom,
            BottomRight,
            Right,
            TopRight,
        ] {
            let resize = Resize {
                original: Bounds::new((100, 100).into(), (200, 150).into()),
                edge,
                finished: Option::None,
            };
            let size = resize.size((30, 20).into(), (0, 0).into(), (0, 0).into());
            let origin = resize.origin(size);
            let (x, y) = resize.direction();
            if x < 0 {
                assert_eq!(origin.x + size.w, 300);
            } else {
                assert_eq!(origin.x, 100);
            }
            if y < 0 {
                assert_eq!(origin.y + size.h, 250);
            } else {
                assert_eq!(origin.y, 100);
            }
        }
    }

    #[test]
    fn extreme_motion_saturates_instead_of_overflowing() {
        let resize = Resize {
            original: Bounds::new((0, 0).into(), (200, 150).into()),
            edge: ResizeEdge::TopLeft,
            finished: None,
        };
        assert_eq!(
            resize.size((i32::MIN, i32::MAX).into(), (0, 0).into(), (0, 0).into()),
            (i32::MAX, 1).into()
        );
    }

    #[test]
    fn minimum_wins_over_a_contradictory_maximum() {
        let resize = Resize {
            original: Bounds::new((0, 0).into(), (200, 150).into()),
            edge: ResizeEdge::BottomRight,
            finished: None,
        };
        assert_eq!(
            resize.size((30, 20).into(), (300, 300).into(), (100, 100).into()),
            (300, 300).into()
        );
    }
}
