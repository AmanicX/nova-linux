//! Unprivileged, nested rendering bring-up. No session or DRM ownership.
#[cfg(feature = "drm")]
mod cursor;
#[cfg(feature = "drm")]
mod cursor_theme;
#[cfg(feature = "drm")]
mod drm;
#[cfg(feature = "drm")]
mod drm_gpu;
mod input;
mod interaction;
mod minimize;
mod protocol;
mod selection;
mod server;
mod shelf;
#[cfg(test)]
mod tests;
mod wallpaper;
mod window_motion;
mod window_scene;

use protocol::App;
use smithay::{
    backend::{
        renderer::{
            damage::OutputDamageTracker,
            element::{memory::MemoryRenderBufferRenderElement, render_elements},
            gles::GlesRenderer,
            Color32F,
        },
        winit::{self, WinitEvent, WinitGraphicsBackend},
    },
    reexports::{calloop::EventLoop, wayland_server::Display, winit::window::Window},
    utils::Transform,
};
use std::{
    error::Error,
    time::{Duration, Instant},
};

render_elements! {
    NestedElement<=GlesRenderer>;
    Window=window_scene::WindowElement<GlesRenderer>,
    Memory=MemoryRenderBufferRenderElement<GlesRenderer>,
}

fn present(
    backend: &mut WinitGraphicsBackend<GlesRenderer>,
    state: &mut App,
    tracker: &mut OutputDamageTracker,
    scene: &mut window_scene::WindowScene<GlesRenderer>,
    since: Instant,
) -> Result<(), Box<dyn Error>> {
    let size = backend.window_size();
    if size.w <= 0 || size.h <= 0 {
        state.closing_windows = false;
        return Ok(());
    }
    let age = if std::mem::take(&mut state.repaint) {
        *tracker = OutputDamageTracker::new(size, 1., Transform::Flipped180);
        0
    } else {
        backend.buffer_age().unwrap_or(0)
    };
    let (renderer, mut target) = backend.bind()?;
    let size = size.to_logical(1);
    let mut elements: Vec<_> = state
        .shelf
        .elements(renderer, size)?
        .into_iter()
        .map(NestedElement::from)
        .collect();
    elements.extend(
        scene
            .elements(state, renderer)
            .into_iter()
            .map(NestedElement::from),
    );
    if let Some(wallpaper) = &state.wallpaper {
        elements.push(wallpaper.element(renderer, size)?.into());
    }
    let result = tracker.render_output(
        renderer,
        &mut target,
        age,
        &elements,
        Color32F::new(0.12, 0.13, 0.14, 1.),
    )?;
    drop(target);
    if let Some(damage) = result.damage {
        backend.submit(Some(damage))?;
        if state.trace_frames {
            eprintln!("nova-present rectangles={} age={age}", damage.len());
        }
    }
    for window in state.shell.toplevel_surfaces() {
        protocol::frame_done(window.wl_surface(), since.elapsed().as_millis() as u32);
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    if std::env::args().nth(1).as_deref() == Some("--drm") {
        #[cfg(feature = "drm")]
        return drm::run();
        #[cfg(not(feature = "drm"))]
        return Err("DRM backend requires cargo build --features drm".into());
    }
    let mut display = Display::new()?;
    let mut events = EventLoop::<App>::try_new()?;
    let (mut backend, input) = winit::init_from_attributes::<GlesRenderer>(
        Window::default_attributes().with_title("nova-linux · nested compositor"),
    )?;
    let mut state = App::new(&display.handle(), backend.window_size())?;
    let mut tracker = OutputDamageTracker::new(backend.window_size(), 1., Transform::Flipped180);
    let mut scene = window_scene::WindowScene::default();
    events
        .handle()
        .insert_source(input, |event, _, app| match event {
            WinitEvent::CloseRequested => app.running = false,
            WinitEvent::Resized { size, .. } => app.resize_output(size),
            WinitEvent::Redraw => {
                app.dirty = true;
                app.repaint = true;
            }
            WinitEvent::Input(event) => app.input(event),
            WinitEvent::Focus(false) => {
                app.input_enabled = false;
                app.leave_host();
            }
            WinitEvent::Focus(true) => app.input_enabled = true,
        })?;
    let name = server::attach(&mut display, &events)?;
    println!("WAYLAND_DISPLAY={}", name.to_string_lossy());
    server::launch_client(name, &events)?;
    let since = Instant::now();
    let mut next_frame = since;
    let mut interval = Duration::from_secs_f64(1. / 60.);
    while state.running {
        let timeout = (state.dirty || state.motion_deadline().is_some())
            .then(|| next_frame.saturating_duration_since(Instant::now()));
        events.dispatch(timeout, &mut state)?;
        if std::mem::take(&mut state.dispatch_pending) {
            display.dispatch_clients(&mut state)?;
        }
        if (state.dirty || state.motion_deadline().is_some()) && Instant::now() >= next_frame {
            if state.repaint {
                if let Some(rate) = backend
                    .window()
                    .current_monitor()
                    .and_then(|m| m.refresh_rate_millihertz())
                    .filter(|r| *r > 0)
                {
                    interval = Duration::from_secs_f64(1000. / f64::from(rate));
                }
            }
            next_frame = Instant::now() + interval;
            state.dirty = false;
            state.sample_motion(interval);
            state.space.refresh();
            present(&mut backend, &mut state, &mut tracker, &mut scene, since)?;
        }
        display.flush_clients()?;
        if state.client_finished && !state.dirty && !state.closing_windows {
            break;
        }
    }
    if state.client_failed {
        return Err("supervised client failed".into());
    }
    Ok(())
}
