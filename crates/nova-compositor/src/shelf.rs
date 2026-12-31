//! Window buttons provide geometry; minimize.rs owns the transition.
use crate::minimize;
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                Kind,
            },
            ImportMem,
        },
    },
    desktop::Window,
    utils::{Logical, Point, Rectangle, Size, Transform},
};

const TILE: i32 = 44;
const GAP: i32 = 8;
const MARGIN: i32 = 12;

struct Button {
    window: Window,
    visible: MemoryRenderBuffer,
    minimized: MemoryRenderBuffer,
}

#[derive(Default)]
pub struct Shelf {
    buttons: Vec<Option<Button>>,
    pub pressed: Option<Window>,
}

fn tile(minimized: bool) -> MemoryRenderBuffer {
    let background: u32 = if minimized { 0xff283243 } else { 0xff161c26 };
    let border: u32 = if minimized { 0xffa7cdfd } else { 0xffedf3fc };
    let mut pixels = Vec::with_capacity((TILE * TILE * 4) as usize);
    for y in 0..TILE {
        for x in 0..TILE {
            let corner_x = x.min(TILE - 1 - x);
            let corner_y = y.min(TILE - 1 - y);
            let rounded_corner =
                corner_x < 8 && corner_y < 8 && (7 - corner_x).pow(2) + (7 - corner_y).pow(2) > 49;
            let frame = (12..32).contains(&x)
                && (13..29).contains(&y)
                && (!(14..30).contains(&x) || !(17..27).contains(&y));
            let indicator = minimized && (19..25).contains(&x) && (33..35).contains(&y);
            let color = if rounded_corner {
                0
            } else if frame || indicator {
                border
            } else {
                background
            };
            pixels.extend_from_slice(&color.to_ne_bytes());
        }
    }
    MemoryRenderBuffer::from_slice(
        &pixels,
        Fourcc::Argb8888,
        (TILE, TILE),
        1,
        Transform::Normal,
        None,
    )
}

impl Shelf {
    pub fn add(&mut self, window: Window) {
        let button = Some(Button {
            window,
            visible: tile(false),
            minimized: tile(true),
        });
        if let Some(slot) = self.buttons.iter_mut().find(|slot| slot.is_none()) {
            *slot = button;
        } else {
            self.buttons.push(button);
        }
    }

    pub fn remove(&mut self, window: &Window) {
        if let Some(slot) = self
            .buttons
            .iter_mut()
            .find(|slot| slot.as_ref().is_some_and(|button| &button.window == window))
        {
            *slot = None;
        }
        while self.buttons.last().is_some_and(Option::is_none) {
            self.buttons.pop();
        }
    }

    fn layout(
        &self,
        size: Size<i32, Logical>,
    ) -> impl Iterator<Item = (&Button, Rectangle<i32, Logical>)> {
        let capacity = if size.h >= TILE + 2 * MARGIN {
            (size.w.saturating_sub(2 * MARGIN - GAP).max(0) / (TILE + GAP)) as usize
        } else {
            0
        };
        self.buttons
            .iter()
            .take(capacity)
            .enumerate()
            .filter_map(move |(index, slot)| {
                let x = MARGIN + index as i32 * (TILE + GAP);
                let y = size.h - MARGIN - TILE;
                let bounds = Rectangle::new((x, y).into(), (TILE, TILE).into());
                Some((slot.as_ref()?, bounds))
            })
    }

    pub fn target(&self, window: &Window, size: Size<i32, Logical>) -> Option<Point<i32, Logical>> {
        self.layout(size)
            .find(|(button, _)| &button.window == window)
            .map(|(_, bounds)| bounds.loc + Point::from((TILE / 2, TILE / 2)))
    }

    pub fn window_at(
        &self,
        point: Point<f64, Logical>,
        size: Size<i32, Logical>,
    ) -> Option<&Window> {
        self.layout(size)
            .find(|(_, bounds)| bounds.to_f64().contains(point))
            .map(|(button, _)| &button.window)
    }

    pub fn elements<R: ImportMem>(
        &self,
        renderer: &mut R,
        size: Size<i32, Logical>,
    ) -> Result<Vec<MemoryRenderBufferRenderElement<R>>, R::Error>
    where
        R::TextureId: Send + Clone + 'static,
    {
        self.layout(size)
            .map(|(button, bounds)| {
                let buffer = if minimize::state(&button.window).is_some_and(|state| state.hidden) {
                    &button.minimized
                } else {
                    &button.visible
                };
                MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    bounds.loc.to_f64().to_physical(1.),
                    buffer,
                    None,
                    None,
                    None,
                    Kind::Unspecified,
                )
            })
            .collect()
    }
}
