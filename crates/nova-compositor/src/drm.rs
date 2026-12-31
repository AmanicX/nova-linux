//! Single-output software fallback bring-up. Device access is mediated by libseat.
//! Tracks mode changes on the selected connector; does not switch GPUs or connectors.
use crate::{
    protocol::{self, App},
    server,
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
        renderer::{damage::OutputDamageTracker, pixman::PixmanRenderer, Bind, Color32F},
        session::{libseat::LibSeatSession, Event as SessionEvent, Session},
        udev::{primary_gpu, UdevBackend, UdevEvent},
    },
    reexports::{
        calloop::EventLoop,
        drm::{
            buffer::Buffer as DrmBuffer,
            control::{connector, Device as ControlDevice, Mode, ModeTypeFlags},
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
    buffers: [Buffer; 2],
    image: Image<'static, 'static>,
    tracker: OutputDamageTracker,
    index: usize,
}

impl Scanout {
    fn new(fd: &DrmDeviceFd, mode: Mode) -> Result<Self, Box<dyn Error>> {
        let (width, height) = mode.size();
        let size = (i32::from(width), i32::from(height)).into();
        Ok(Self {
            mode,
            size,
            buffers: [
                Buffer::new(fd, width.into(), height.into())?,
                Buffer::new(fd, width.into(), height.into())?,
            ],
            image: Image::new(FormatCode::X8R8G8B8, width.into(), height.into(), true)?,
            tracker: OutputDamageTracker::new(size, 1., Transform::Normal),
            index: 0,
        })
    }

    fn interval(&self) -> Duration {
        let mode: smithay::output::Mode = self.mode.into();
        Duration::from_secs_f64(1000. / f64::from(mode.refresh.max(1_000)))
    }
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

fn scanout(surface: &DrmSurface, buffer: &Buffer) -> Result<(), Box<dyn Error>> {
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
            fb: *buffer.framebuffer.as_ref(),
            fence: None,
        }),
    };
    if surface.commit_pending() {
        surface.commit([plane], true)?;
    } else {
        surface.page_flip([plane], true)?;
    }
    Ok(())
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
    let mut output = Scanout::new(&fd, mode)?;
    let mut retired = None;
    let mut renderer = PixmanRenderer::new()?;
    let mut scene = crate::window_scene::WindowScene::default();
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
        "nova-linux DRM software fallback: {} {:?} {}x{}; one output",
        path.display(),
        connector.interface(),
        width,
        height
    );
    let since = Instant::now();
    let mut pending = false;
    let mut callbacks: Vec<WlCallback> = Vec::new();
    while state.running {
        if pending || !device.is_active() {
            events.dispatch(None, &mut state)?;
        } else {
            let timeout = if state.dirty || reprobe.get() {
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
        if !pending && device.is_active() && reprobe.replace(false) {
            match device.get_connector(connector.handle(), true) {
                Ok(info) => {
                    if let Some(mode) = preferred_mode(&info).filter(|mode| *mode != output.mode) {
                        match Scanout::new(&fd, mode) {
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
            && device.is_active()
        {
            state.dirty = false;
            let changing_mode = replacement.is_some();
            let previous_mode = output.mode;
            let frame = replacement.as_mut().unwrap_or(&mut output);
            state.sample_motion(frame.interval());
            state.space.refresh();
            let mut elements =
                crate::cursor::elements(&state, &mut renderer, &cursor, &mut cursor_theme)?;
            let size = frame.size.to_logical(1);
            elements.extend(
                state
                    .shelf
                    .elements(&mut renderer, size)?
                    .into_iter()
                    .map(crate::cursor::NativeElement::from),
            );
            elements.extend(
                scene
                    .elements(&mut state, &mut renderer)
                    .into_iter()
                    .map(crate::cursor::NativeElement::from),
            );
            if let Some(wallpaper) = &state.wallpaper {
                elements.push(wallpaper.element(&mut renderer, size)?.into());
            }
            let mut target = renderer.bind(&mut frame.image)?;
            let result = frame.tracker.render_output(
                &mut renderer,
                &mut target,
                1,
                &elements,
                Color32F::new(0.12, 0.13, 0.14, 1.),
            )?;
            let damaged = result.damage.is_some();
            drop(target);
            for window in state.shell.toplevel_surfaces() {
                callbacks.extend(protocol::take_frames(window.wl_surface()));
            }
            if damaged || surface.commit_pending() || changing_mode {
                frame.buffers[frame.index].copy(&fd, &frame.image)?;
                let submitted = if changing_mode {
                    match surface.use_mode(frame.mode) {
                        Ok(()) => match scanout(&surface, &frame.buffers[frame.index]) {
                            Ok(()) => true,
                            Err(error) => {
                                surface.use_mode(previous_mode)?;
                                eprintln!("nova-output mode commit failed: {error}");
                                false
                            }
                        },
                        Err(error) => {
                            eprintln!("nova-output mode rejected: {error}");
                            false
                        }
                    }
                } else {
                    scanout(&surface, &frame.buffers[frame.index])?;
                    true
                };
                frame.index ^= usize::from(submitted);
                pending = submitted;
                if let Some(next) = replacement {
                    if submitted {
                        state.set_output_mode(next.mode.into());
                        state.end_drag();
                        state.refresh_pointer_focus(SERIAL_COUNTER.next_serial(), 0);
                        eprintln!("nova-output mode {}x{}", next.size.w, next.size.h);
                        // Keep the old framebuffer alive until this commit reaches scanout.
                        let previous = std::mem::replace(&mut output, next);
                        retired = Some(previous);
                    } else {
                        state.dirty = true;
                    }
                }
                if state.trace_frames && submitted {
                    eprintln!("nova-present drm-software");
                }
            } else {
                for callback in callbacks.drain(..) {
                    callback.done(since.elapsed().as_millis() as u32);
                }
            }
        }
        display.flush_clients()?;
        if state.client_finished
            && ((!pending && !state.dirty && !state.closing_windows) || !device.is_active())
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
