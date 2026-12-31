//! Renderer-local copies of the last composed window elements. A closing
//! window keeps only these render elements, never a place in input or layout.
use crate::{minimize, protocol::App, window_motion::lifecycle_spring};
use nova_motion::Spring;
use smithay::{
    backend::renderer::{
        element::{
            surface::{WaylandSurfaceRenderElement, WaylandSurfaceTexture},
            utils::{Relocate, RelocateRenderElement, RescaleRenderElement},
            AsRenderElements, Element, Id, RenderElement,
        },
        utils::{CommitCounter, DamageSet, OpaqueRegions},
        Frame, ImportAll, Renderer, Texture,
    },
    desktop::Window,
    utils::{Buffer, Physical, Point, Rectangle, Scale, Transform},
};
use std::{collections::HashSet, rc::Rc, time::Duration};

const CLOSE_LIMIT: Duration = Duration::from_millis(200);

pub type WindowElement<R> = RelocateRenderElement<RescaleRenderElement<Surface<R>>>;

struct WindowFrame<R: Renderer> {
    window: Window,
    origin: Point<i32, Physical>,
    scale: f64,
    offset: Point<i32, Physical>,
    surfaces: Vec<Rc<WaylandSurfaceRenderElement<R>>>,
    closing: Option<(Spring, Duration)>,
}

pub struct WindowScene<R: Renderer> {
    frames: Vec<WindowFrame<R>>,
}

impl<R: Renderer> Default for WindowScene<R> {
    fn default() -> Self {
        Self { frames: Vec::new() }
    }
}

impl<R: Renderer + ImportAll> WindowScene<R>
where
    R::TextureId: Clone + Texture + 'static,
{
    pub fn elements(&mut self, app: &mut App, renderer: &mut R) -> Vec<WindowElement<R>> {
        let now = app.motion_epoch.elapsed();
        let mapped: HashSet<_> = app
            .space
            .elements()
            .filter_map(Window::toplevel)
            .map(|top| top.wl_surface())
            .collect();
        let mut frames: Vec<_> = app
            .space
            .elements()
            .rev()
            .filter_map(|window| {
                let transition = minimize::state(window);
                if transition.is_some_and(|state| state.hidden && !minimize::running(window)) {
                    return None;
                }
                let logical_origin = app.visual_origin(window)?;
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
                let surfaces = window
                    .render_elements::<WaylandSurfaceRenderElement<R>>(
                        renderer,
                        origin,
                        1.0.into(),
                        1.,
                    )
                    .into_iter()
                    .map(Rc::new)
                    .collect();
                Some(WindowFrame {
                    window: window.clone(),
                    origin,
                    scale,
                    offset,
                    surfaces,
                    closing: None,
                })
            })
            .collect();
        app.closing_windows = false;
        if !app.reduced_motion {
            for (index, mut previous) in self.frames.drain(..).enumerate() {
                let Some(top) = previous.window.toplevel() else {
                    continue;
                };
                if mapped.contains(top.wl_surface()) || previous.surfaces.is_empty() {
                    continue;
                }
                let (_, deadline) = *previous.closing.get_or_insert_with(|| {
                    if app.trace_frames {
                        eprintln!("nova-close start");
                    }
                    (lifecycle_spring(1., 0., now), now + CLOSE_LIMIT)
                });
                if now < deadline {
                    frames.insert(index.min(frames.len()), previous);
                    app.closing_windows = true;
                } else if app.trace_frames {
                    eprintln!("nova-close settled");
                }
            }
        }

        let elements = frames
            .iter()
            .flat_map(|frame| {
                let opacity = frame.closing.map_or(1., |(spring, _)| {
                    spring.sample(now).value.clamp(0., 1.) as f32
                });
                frame.surfaces.iter().map(move |element| {
                    let surface = Surface {
                        element: Rc::clone(element),
                        opacity,
                    };
                    let scaled =
                        RescaleRenderElement::from_element(surface, frame.origin, frame.scale);
                    RelocateRenderElement::from_element(scaled, frame.offset, Relocate::Relative)
                })
            })
            .collect();
        self.frames = frames;
        elements
    }
}

pub struct Surface<R: Renderer> {
    element: Rc<WaylandSurfaceRenderElement<R>>,
    opacity: f32,
}

impl<R: Renderer + ImportAll> Element for Surface<R> {
    fn id(&self) -> &Id {
        self.element.id()
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.element.src()
    }

    fn transform(&self) -> Transform {
        self.element.transform()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.element.geometry(scale)
    }

    fn current_commit(&self) -> CommitCounter {
        self.element.current_commit()
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        self.element.damage_since(scale, commit)
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        if self.opacity < 1. {
            OpaqueRegions::default()
        } else {
            self.element.opaque_regions(scale)
        }
    }

    fn alpha(&self) -> f32 {
        self.element.alpha() * self.opacity
    }
}

impl<R: Renderer + ImportAll> RenderElement<R> for Surface<R>
where
    R::TextureId: Texture + 'static,
{
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
    ) -> Result<(), R::Error> {
        if self.opacity == 1. {
            return self.element.draw(frame, src, dst, damage, opaque_regions);
        }
        let alpha = self.alpha();
        match self.element.texture() {
            WaylandSurfaceTexture::Texture(texture) => frame.render_texture_from_to(
                texture,
                src,
                dst,
                damage,
                &[],
                self.transform(),
                alpha,
            ),
            WaylandSurfaceTexture::SolidColor(color) => {
                frame.draw_solid(dst, damage, *color * alpha)
            }
        }
    }
}
