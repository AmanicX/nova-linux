//! Small software fallback pointer; client cursor surfaces keep their hotspot.
use crate::protocol::App;
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                render_elements,
                surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
                Kind,
            },
            ImportAll, ImportMem, Renderer, Texture,
        },
    },
    input::pointer::{CursorImageStatus, CursorImageSurfaceData},
    utils::Transform,
    wayland::compositor::with_states,
};

render_elements! {
    pub NativeElement<R> where R: ImportAll + ImportMem, R::TextureId: Texture + 'static;
    Surface=WaylandSurfaceRenderElement<R>,
    Window=crate::window_scene::WindowElement<R>,
    Memory=MemoryRenderBufferRenderElement<R>,
}

pub fn default_pointer() -> MemoryRenderBuffer {
    let mut pixels = vec![0_u8; 16 * 22 * 4];
    for y in 0..20 {
        for x in 0..12 {
            let edge = y / 2;
            if (y < 18 && x <= edge.min(10)) || ((12..21).contains(&y) && (5..8).contains(&x)) {
                let border = x == 0 || x == edge || y == 0 || y == 17;
                let color: u32 = if border { 0xff202326 } else { 0xfff2f3ef };
                pixels[(y * 16 + x) * 4..(y * 16 + x + 1) * 4]
                    .copy_from_slice(&color.to_ne_bytes());
            }
        }
    }
    MemoryRenderBuffer::from_slice(
        &pixels,
        Fourcc::Argb8888,
        (16, 22),
        1,
        Transform::Normal,
        None,
    )
}

pub fn elements<R: Renderer + ImportMem + ImportAll>(
    app: &App,
    renderer: &mut R,
    fallback: &MemoryRenderBuffer,
    theme: &mut crate::cursor_theme::NamedCursors,
) -> Result<Vec<NativeElement<R>>, R::Error>
where
    R::TextureId: Send + Clone + Texture + 'static,
{
    let themed = theme.frame(&app.cursor_image, app.reduced_motion);
    match &app.cursor_image {
        CursorImageStatus::Hidden => Ok(Vec::new()),
        CursorImageStatus::Surface(surface) => {
            let hotspot = with_states(surface, |states| {
                states
                    .data_map
                    .get::<CursorImageSurfaceData>()
                    .and_then(|data| data.lock().ok().map(|image| image.hotspot))
            })
            .unwrap_or_default();
            let location = (app.cursor - hotspot.to_f64())
                .to_i32_round()
                .to_physical(1);
            Ok(render_elements_from_surface_tree(
                renderer,
                surface,
                location,
                1.,
                1.,
                Kind::Cursor,
            ))
        }
        CursorImageStatus::Named(_) => {
            let (buffer, position) = themed.map_or((fallback, app.cursor), |frame| {
                (&frame.buffer, app.cursor - frame.hotspot.to_f64())
            });
            let memory = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                position.to_physical(1.),
                buffer,
                None,
                None,
                None,
                Kind::Cursor,
            )?;
            Ok(vec![memory.into()])
        }
    }
}
