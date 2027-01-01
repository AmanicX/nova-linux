//! Single-output software fallback bring-up. Device access is mediated by libseat.
//! Tracks mode changes on the selected connector; does not switch GPUs or connectors.
use crate::{
    cursor::NativeElement,
    cursor_theme::NamedCursors,
    drm_gpu::{Gpu, GpuBuffer},
    protocol::{self, App},
    server,
    window_scene::WindowScene,
};
use smithay::{
    backend::{
        allocator::{
            dumb::{DumbAllocator, DumbBuffer},
            Allocator, Fourcc, Modifier,
        },
        drm::{
            dumb::{framebuffer_from_dumb_buffer, DumbFramebuffer},
            DrmDevice, DrmDeviceFd, DrmEvent, DrmSurface, PlaneConfig, PlaneState,
        },
        input::{ButtonState, Device, InputEvent, KeyState, KeyboardKeyEvent, PointerButtonEvent},
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            damage::OutputDamageTracker, element::memory::MemoryRenderBuffer, gles::GlesRenderer,
            pixman::PixmanRenderer, sync::SyncPoint, Bind, Color32F, ImportAll, ImportMem,
            Renderer, Texture,
        },
        session::{libseat::LibSeatSession, Event as SessionEvent, Session},
        udev::{primary_gpu, UdevBackend, UdevEvent},
    },
    reexports::{
        calloop::EventLoop,
        drm::{
            buffer::Buffer as DrmBuffer,
            control::{connector, framebuffer, Device as ControlDevice, Mode, ModeTypeFlags},
        },
        input::Libinput,
        pixman::{FormatCode, Image},
        rustix::fs::OFlags,
        wayland_server::{protocol::wl_callback::WlCallback, Display},
    },
    utils::{DeviceFd, Physical, Rectangle, Size, Transform, SERIAL_COUNTER},
};
use std::{
    cell::Cell,
    error::Error,
    io,
    os::fd::{AsFd, BorrowedFd},
    rc::Rc,
    time::{Duration, Instant},
};

fn invalid(message: &str) -> io::Error {
    io::Error::other(message)
}

struct Buffer {
    framebuffer: DumbFramebuffer,
    buffer: DumbBuffer,
}

impl Buffer {
    fn new(fd: &DrmDeviceFd, width: u32, height: u32) -> Result<Self, Box<dyn Error>> {
        let buffer = DumbAllocator::new(fd.clone()).create_buffer(
            width,
            height,
            Fourcc::Xrgb8888,
            &[Modifier::Linear],
        )?;
        let framebuffer = framebuffer_from_dumb_buffer(fd, &buffer, true)?;
        Ok(Self {
            framebuffer,
            buffer,
        })
    }

    fn copy(&self, fd: &DrmDeviceFd, image: &Image<'_, '_>) -> Result<(), Box<dyn Error>> {
        let mut handle = *self.buffer.handle();
        let stride = handle.pitch() as usize;
        let mut mapping = fd.map_dumb_buffer(&mut handle)?;
        let row = image
            .width()
            .checked_mul(4)
            .ok_or_else(|| invalid("image stride overflow"))?;
        if stride < row || mapping.len() < stride * image.height() {
            return Err(invalid("DRM buffer is smaller than the render target").into());
        }
        // Pixman owns this tightly bounded image until after copying. No other
        // alias can mutate it here; the renderer target was already dropped.
        let bytes = unsafe {
            std::slice::from_raw_parts(image.data().cast::<u8>(), image.stride() * image.height())
        };
        for (source, dest) in bytes.chunks(image.stride()).zip(mapping.chunks_mut(stride)) {
            dest[..row].copy_from_slice(&source[..row]);
        }
        Ok(())
    }
}

struct Scanout {
    mode: Mode,
    size: Size<i32, Physical>,
    storage: Storage,
    tracker: OutputDamageTracker,
    index: usize,
    ages: [usize; 2],
}

enum Storage {
    Software {
        buffers: [Buffer; 2],
        image: Image<'static, 'static>,
    },
    Gbm([GpuBuffer; 2]),
}

enum Backend {
    Software(PixmanRenderer, WindowScene<PixmanRenderer>),
    Gpu(Box<Gpu>, WindowScene<GlesRenderer>),
}

impl Backend {
    fn software() -> Result<Self, Box<dyn Error>> {
        Ok(Self::Software(
            PixmanRenderer::new()?,
            WindowScene::default(),
        ))
    }

    fn allocate(&mut self, fd: &DrmDeviceFd, mode: Mode) -> Result<Scanout, Box<dyn Error>> {
        let (width, height) = mode.size();
        let size = (i32::from(width), i32::from(height)).into();
        let storage = match self {
            Self::Gpu(gpu, _) => Storage::Gbm(gpu.buffers(fd, width, height)?),
            Self::Software(..) => Storage::Software {
                buffers: [
                    Buffer::new(fd, width.into(), height.into())?,
                    Buffer::new(fd, width.into(), height.into())?,
                ],
                image: Image::new(FormatCode::X8R8G8B8, width.into(), height.into(), true)?,
            },
        };
        Ok(Scanout {
            mode,
            size,
            storage,
            tracker: OutputDamageTracker::new(size, 1., Transform::Normal),
            index: 0,
            ages: [0; 2],
        })
    }

    fn compose(
        &mut self,
        output: &mut Scanout,
        state: &mut App,
        cursor: &MemoryRenderBuffer,
        theme: &mut NamedCursors,
    ) -> Result<(bool, SyncPoint), Box<dyn Error>> {
        match (self, &mut output.storage) {
            (Self::Software(renderer, scene), Storage::Software { image, .. }) => render(
                renderer,
                scene,
                image,
                &mut output.tracker,
                1,
                output.size,
                state,
                cursor,
                theme,
            ),
            (Self::Gpu(gpu, scene), Storage::Gbm(buffers)) => render(
                &mut gpu.renderer,
                scene,
                &mut buffers[output.index].target,
                &mut output.tracker,
                output.ages[output.index],
                output.size,
                state,
                cursor,
                theme,
            ),
            _ => Err(invalid("scanout buffers do not match the renderer").into()),
        }
    }
}

impl Scanout {
    fn interval(&self) -> Duration {
        let mode: smithay::output::Mode = self.mode.into();
        Duration::from_secs_f64(1000. / f64::from(mode.refresh.max(1_000)))
    }

    fn handle(&self) -> framebuffer::Handle {
        match &self.storage {
            Storage::Software { buffers, .. } => *buffers[self.index].framebuffer.as_ref(),
            Storage::Gbm(buffers) => buffers[self.index].handle(),
        }
    }

    fn submitted(&mut self) {
        for age in self.ages.iter_mut().filter(|age| **age != 0) {
            *age = age.saturating_add(1);
        }
        self.ages[self.index] = 1;
        self.index ^= 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn render<R, Target>(
    renderer: &mut R,
    scene: &mut WindowScene<R>,
    target: &mut Target,
    tracker: &mut OutputDamageTracker,
    age: usize,
    size: Size<i32, Physical>,
    state: &mut App,
    cursor: &MemoryRenderBuffer,
    theme: &mut NamedCursors,
) -> Result<(bool, SyncPoint), Box<dyn Error>>
where
    R: Renderer + ImportAll + ImportMem + Bind<Target>,
    R::TextureId: Send + Clone + Texture + 'static,
    R::Error: 'static,
{
    let mut elements = crate::cursor::elements(state, renderer, cursor, theme)?;
    let size = size.to_logical(1);
    elements.extend(
        state
            .shelf
            .elements(renderer, size)?
            .into_iter()
            .map(NativeElement::from),
    );
    elements.extend(
        scene
            .elements(state, renderer)
            .into_iter()
            .map(NativeElement::from),
    );
    if let Some(wallpaper) = &state.wallpaper {
        elements.push(wallpaper.element(renderer, size)?.into());
    }
    let mut target = renderer.bind(target)?;
    let result = tracker.render_output(
        renderer,
        &mut target,
        age,
        &elements,
        Color32F::new(0.12, 0.13, 0.14, 1.),
    )?;
    Ok((result.damage.is_some(), result.sync))
}

fn preferred_mode(info: &connector::Info) -> Option<Mode> {
    if info.state() != connector::State::Connected {
        return None;
    }
    info.modes()
        .iter()
        .find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
        .or_else(|| info.modes().first())
        .copied()
}

fn scanout(
    surface: &DrmSurface,
    fb: framebuffer::Handle,
    fence: Option<BorrowedFd<'_>>,
    test_only: bool,
) -> Result<(), Box<dyn Error>> {
    let size = surface.pending_mode().size();
    let size = (i32::from(size.0), i32::from(size.1)).into();
    let plane = PlaneState {
        handle: surface.plane(),
        config: Some(PlaneConfig {
            src: Rectangle::from_size(size).to_f64(),
            dst: Rectangle::from_size((size.w, size.h).into()),
            transform: Transform::Normal,
            alpha: 1.,
            damage_clips: None,
            fb,
            fence,
        }),
    };
    if test_only {
        surface.test_state([plane], true)?;
    } else if surface.commit_pending() {
        surface.commit([plane], true)?;
    } else {
        surface.page_flip([plane], true)?;
    }
    Ok(())
}

struct PreparedFrame {
    replacement: Option<Scanout>,
    sync: SyncPoint,
    started: Instant,
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let (mut session, notifier) = LibSeatSession::new()?;
    let mut events = EventLoop::<App>::try_new()?;
    let path = primary_gpu(session.seat())?.ok_or_else(|| invalid("no DRM card on this seat"))?;
    let raw = session.open(&path, OFlags::RDWR | OFlags::CLOEXEC)?;
    let fd = DrmDeviceFd::new(DeviceFd::from(raw));
    let (mut device, device_events) = DrmDevice::new(fd.clone(), false)?;
    let resources = device.resource_handles()?;
    let connector = resources
        .connectors()
        .iter()
        .filter_map(|handle| device.get_connector(*handle, true).ok())
        .find(|info| info.state() == connector::State::Connected)
        .ok_or_else(|| invalid("no connected output"))?;
    let mode = preferred_mode(&connector).ok_or_else(|| invalid("output has no modes"))?;
    let crtc = connector
        .encoders()
        .iter()
        .filter_map(|handle| device.get_encoder(*handle).ok())
        .flat_map(|encoder| resources.filter_crtcs(encoder.possible_crtcs()))
        .next()
        .ok_or_else(|| invalid("output has no usable CRTC"))?;
    let surface = device.create_surface(crtc, mode, &[connector.handle()])?;
    let (width, height) = mode.size();
    let preference = std::env::var("NOVA_RENDERER").unwrap_or_else(|_| "auto".into());
    if !matches!(preference.as_str(), "auto" | "gpu" | "software") {
        return Err(invalid("NOVA_RENDERER must be auto, gpu, or software").into());
    }
    let try_gpu = || -> Result<_, Box<dyn Error>> {
        let gpu = Gpu::new(&fd, &surface)?;
        let mut backend = Backend::Gpu(Box::new(gpu), WindowScene::default());
        let output = backend.allocate(&fd, mode)?;
        scanout(&surface, output.handle(), None, true)?;
        Ok((backend, output))
    };
    let gpu = (preference != "software").then(try_gpu);
    let (mut backend, mut output) = match gpu {
        Some(Ok(pair)) => pair,
        Some(Err(error)) if preference == "gpu" => {
            return Err(io::Error::other(format!("GPU rendering required: {error}")).into());
        }
        failed => {
            if let Some(Err(error)) = failed {
                eprintln!("nova-renderer GPU unavailable: {error}");
            }
            let mut backend = Backend::software()?;
            let output = backend.allocate(&fd, mode)?;
            (backend, output)
        }
    };
    let (backend_name, kms_fence) = match &backend {
        Backend::Gpu(gpu, _) => {
            eprintln!("nova-renderer gles-gbm: {}", gpu.name);
            ("gles-gbm", gpu.kms_fence)
        }
        Backend::Software(..) => {
            eprintln!("nova-renderer pixman");
            ("drm-software", false)
        }
    };
    let mut retired = None;
    let mut display = Display::<App>::new()?;
    let mut state = App::new(&display.handle(), output.size)?;
    smithay::wayland::cursor_shape::CursorShapeManagerState::new::<App>(&display.handle());
    state.software_cursor = true;
    let cursor = crate::cursor::default_pointer();
    let mut cursor_theme = crate::cursor_theme::NamedCursors::new();
    state.set_output_mode(mode.into());
    let name = server::attach(&mut display, &events)?;
    let mut input =
        Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
    input
        .udev_assign_seat(&session.seat())
        .map_err(|_| invalid("could not assign libinput seat"))?;
    let mut input_control = input.clone();
    let trace_input = std::env::var_os("NOVA_TRACE_INPUT").is_some();
    events
        .handle()
        .insert_source(LibinputInputBackend::new(input), move |event, _, app| {
            if trace_input {
                match &event {
                    InputEvent::DeviceAdded { device } => {
                        eprintln!("nova-input added {} {}", device.id(), device.name());
                    }
                    InputEvent::DeviceRemoved { device } => {
                        eprintln!("nova-input removed {} {}", device.id(), device.name());
                    }
                    _ => eprintln!("nova-input {event:?}"),
                }
            }
            // Clients see one logical seat. Unplugging one device must not
            // release a key or button still held by another device.
            let seat_changed = match &event {
                InputEvent::Keyboard { event } => {
                    event.count() == u32::from(event.state() == KeyState::Pressed)
                }
                InputEvent::PointerButton { event } => {
                    event.seat_button_count() == u32::from(event.state() == ButtonState::Pressed)
                }
                _ => true,
            };
            if seat_changed {
                app.input(event);
            }
        })?;

    let seat_event = Rc::new(Cell::new(None));
    let seat_callback = seat_event.clone();
    let mut previous_focus = None;
    let reprobe = Rc::new(Cell::new(false));
    let reprobe_callback = reprobe.clone();
    let device_id = device.device_id();
    events
        .handle()
        .insert_source(UdevBackend::new(session.seat())?, move |event, _, _| {
            if matches!(event, UdevEvent::Changed { device_id: changed } if changed == device_id) {
                reprobe_callback.set(true);
            }
        })?;
    events
        .handle()
        .insert_source(notifier, move |event, _, app| {
            if matches!(event, SessionEvent::PauseSession) {
                app.input_enabled = false;
            }
            seat_callback.set(Some(event));
        })?;
    let flipped = Rc::new(Cell::new(false));
    let flipped_callback = flipped.clone();
    events
        .handle()
        .insert_source(device_events, move |event, _, app| match event {
            DrmEvent::VBlank(_) => flipped_callback.set(true),
            DrmEvent::Error(error) => {
                eprintln!("DRM event failed: {error}");
                app.client_failed = true;
                app.running = false;
            }
        })?;
    println!("WAYLAND_DISPLAY={}", name.to_string_lossy());
    server::launch_client(name, &events)?;
    eprintln!(
        "nova-linux DRM: {} {:?} {}x{}; one output",
        path.display(),
        connector.interface(),
        width,
        height
    );
    let since = Instant::now();
    let mut pending = false;
    let mut prepared = None::<PreparedFrame>;
    let mut callbacks: Vec<WlCallback> = Vec::new();
    while state.running {
        if pending || !device.is_active() {
            events.dispatch(None, &mut state)?;
        } else {
            let timeout = if prepared.is_some() {
                Some(Duration::from_millis(1))
            } else if state.dirty || reprobe.get() {
                Some(std::time::Duration::ZERO)
            } else {
                state
                    .motion_deadline()
                    .into_iter()
                    .chain(cursor_theme.deadline)
                    .min()
                    .map(|deadline| deadline.saturating_duration_since(Instant::now()))
            };
            events.dispatch(timeout, &mut state)?;
        }
        if let Some(event) = seat_event.take() {
            match event {
                SessionEvent::PauseSession => {
                    previous_focus = state.keyboard.current_focus().or(previous_focus);
                    state.input_enabled = false;
                    input_control.suspend();
                    device.pause();
                    state.leave_host();
                    pending = false;
                    prepared = None;
                    if state.trace_frames {
                        eprintln!("nova-seat paused");
                    }
                }
                SessionEvent::ActivateSession => {
                    let was_paused = !device.is_active();
                    device.activate(true)?;
                    input_control
                        .resume()
                        .map_err(|_| invalid("could not resume input"))?;
                    state.dirty = true;
                    state.input_enabled = true;
                    if was_paused {
                        output.ages = [0; 2];
                        output.tracker =
                            OutputDamageTracker::new(output.size, 1., Transform::Normal);
                        if let Some(previous) = previous_focus.take() {
                            let window = state
                                .space
                                .elements()
                                .find(|window| {
                                    window
                                        .toplevel()
                                        .is_some_and(|top| top.wl_surface() == &previous)
                                        && !crate::minimize::state(window)
                                            .is_some_and(|state| state.hidden)
                                })
                                .cloned();
                            let serial = SERIAL_COUNTER.next_serial();
                            state.focus_window(window.as_ref(), serial);
                            state.refresh_pointer_focus(serial, 0);
                        }
                        if state.trace_frames {
                            eprintln!("nova-seat resumed");
                        }
                    }
                }
            }
        }
        if let Some(vt) = state.requested_vt.take() {
            session.change_vt(vt)?;
        }
        if std::mem::take(&mut state.dispatch_pending) {
            display.dispatch_clients(&mut state)?;
        }
        if flipped.replace(false) && pending {
            pending = false;
            retired = None;
            let time = since.elapsed().as_millis() as u32;
            for callback in callbacks.drain(..) {
                callback.done(time);
            }
        }
        let mut replacement = None;
        if !pending && prepared.is_none() && device.is_active() && reprobe.replace(false) {
            match device.get_connector(connector.handle(), true) {
                Ok(info) => {
                    if let Some(mode) = preferred_mode(&info).filter(|mode| *mode != output.mode) {
                        match backend.allocate(&fd, mode) {
                            Ok(scanout) => replacement = Some(scanout),
                            Err(error) => eprintln!("nova-output mode allocation failed: {error}"),
                        }
                    }
                }
                Err(error) => eprintln!("nova-output connector probe failed: {error}"),
            }
        }
        let motion_due = state
            .motion_deadline()
            .is_some_and(|deadline| deadline <= Instant::now());
        let cursor_due = cursor_theme
            .deadline
            .is_some_and(|deadline| deadline <= Instant::now());
        if (state.dirty || motion_due || cursor_due || replacement.is_some())
            && !pending
            && prepared.is_none()
            && device.is_active()
        {
            state.dirty = false;
            let changing_mode = replacement.is_some();
            let frame = replacement.as_mut().unwrap_or(&mut output);
            state.sample_motion(frame.interval());
            state.space.refresh();
            let (damaged, sync) = backend.compose(frame, &mut state, &cursor, &mut cursor_theme)?;
            for window in state.shell.toplevel_surfaces() {
                callbacks.extend(protocol::take_frames(window.wl_surface()));
            }
            if damaged || surface.commit_pending() || changing_mode {
                if let Storage::Software { buffers, image } = &frame.storage {
                    buffers[frame.index].copy(&fd, image)?;
                }
                prepared = Some(PreparedFrame {
                    replacement,
                    sync,
                    started: Instant::now(),
                });
            } else {
                for callback in callbacks.drain(..) {
                    callback.done(since.elapsed().as_millis() as u32);
                }
            }
        }
        if let Some(frame) = prepared.as_ref() {
            let fence = kms_fence.then(|| frame.sync.export()).flatten();
            if fence.is_some() || frame.sync.is_reached() {
                let PreparedFrame {
                    mut replacement, ..
                } = prepared.take().unwrap();
                let previous_mode = output.mode;
                let changing = replacement.is_some();
                let frame = replacement.as_mut().unwrap_or(&mut output);
                let submit = || {
                    scanout(
                        &surface,
                        frame.handle(),
                        fence.as_ref().map(AsFd::as_fd),
                        false,
                    )
                };
                let result = if changing {
                    surface
                        .use_mode(frame.mode)
                        .map_err(Box::<dyn Error>::from)
                        .and_then(|()| submit())
                } else {
                    submit()
                };
                match result {
                    Ok(()) => {
                        frame.submitted();
                        pending = true;
                        if let Some(next) = replacement {
                            state.set_output_mode(next.mode.into());
                            state.end_drag();
                            state.refresh_pointer_focus(SERIAL_COUNTER.next_serial(), 0);
                            eprintln!("nova-output mode {}x{}", next.size.w, next.size.h);
                            // Keep the old framebuffer alive until this commit reaches scanout.
                            retired = Some(std::mem::replace(&mut output, next));
                        }
                        if state.trace_frames {
                            eprintln!("nova-present {backend_name}");
                        }
                    }
                    Err(error) if changing => {
                        if surface.pending_mode() != previous_mode {
                            surface.use_mode(previous_mode)?;
                        }
                        eprintln!("nova-output mode commit failed: {error}");
                        state.dirty = true;
                    }
                    Err(error) => return Err(error),
                }
            } else if frame.started.elapsed() >= Duration::from_secs(1) {
                return Err(invalid("GPU render fence timed out").into());
            }
        }
        display.flush_clients()?;
        if state.client_finished
            && ((!pending && prepared.is_none() && !state.dirty && !state.closing_windows)
                || !device.is_active())
        {
            break;
        }
    }
    drop(retired);
    if state.client_failed {
        return Err("supervised client failed".into());
    }
    Ok(())
}
