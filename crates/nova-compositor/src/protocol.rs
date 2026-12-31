// Surface traversal and handler wiring adapted from Smithay's MIT-licensed
// minimal example; see licenses/Smithay-MIT.txt.
use smithay::{
    backend::renderer::utils::{on_commit_buffer_handler, with_renderer_surface_state},
    delegate_compositor, delegate_output, delegate_seat, delegate_shm, delegate_xdg_shell,
    desktop::{Space, Window},
    input::{
        keyboard::{Error as KeyboardError, KeyboardHandle},
        pointer::PointerHandle,
        Seat, SeatHandler, SeatState,
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::wayland_server::{
        backend::ClientData,
        protocol::{wl_buffer::WlBuffer, wl_seat::WlSeat, wl_surface::WlSurface},
        Client, DisplayHandle, Resource,
    },
    utils::{Logical, Physical, Point, Serial, Size},
    wayland::{
        buffer::BufferHandler,
        compositor::{
            get_parent, with_surface_tree_downward, CompositorClientState, CompositorHandler,
            CompositorState, SurfaceAttributes, TraversalAction,
        },
        output::OutputHandler,
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
        },
        shm::{ShmHandler, ShmState},
    },
};

#[derive(Default)]
pub struct ClientState(CompositorClientState);
impl ClientData for ClientState {}

pub struct App {
    pub motion_epoch: std::time::Instant,
    pub next_motion_frame: std::time::Instant,
    pub closing_windows: bool,
    pub reduced_motion: bool,
    display: DisplayHandle,
    pub drag: Option<crate::interaction::Drag>,
    pub cursor: smithay::utils::Point<f64, smithay::utils::Logical>,
    pub pressed_buttons: std::collections::BTreeSet<u32>,
    pub shortcut_keys: std::collections::HashSet<smithay::input::keyboard::Keycode>,
    pub software_cursor: bool,
    pub input_enabled: bool,
    pub requested_vt: Option<i32>,
    pub cursor_image: smithay::input::pointer::CursorImageStatus,
    pub shell: XdgShellState,
    pub shelf: crate::shelf::Shelf,
    pub wallpaper: Option<crate::wallpaper::Wallpaper>,
    pub space: Space<Window>,
    pub output: Output,
    pub keyboard: KeyboardHandle<Self>,
    pub pointer: PointerHandle<Self>,
    compositor: CompositorState,
    shm: ShmState,
    seats: SeatState<Self>,
    pub(crate) data_device: smithay::wayland::selection::data_device::DataDeviceState,
    pub dirty: bool,
    pub repaint: bool,
    pub trace_frames: bool,
    session_events: bool,
    pub running: bool,
    pub client_failed: bool,
    pub client_finished: bool,
    pub dispatch_pending: bool,
}

impl App {
    pub fn new(handle: &DisplayHandle, size: Size<i32, Physical>) -> Result<Self, KeyboardError> {
        let mut seats = SeatState::new();
        let mut seat = seats.new_wl_seat(handle, "nova-nested");
        let keyboard = seat.add_keyboard(Default::default(), 400, 25)?;
        let pointer = seat.add_pointer();
        let output = Output::new(
            "Nova-1".into(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "nova-linux".into(),
                model: "Compositor output".into(),
            },
        );
        output.create_global::<Self>(handle);
        let mut space = Space::default();
        space.map_output(&output, (0, 0));
        let mut state = Self {
            motion_epoch: std::time::Instant::now(),
            next_motion_frame: std::time::Instant::now(),
            closing_windows: false,
            reduced_motion: std::env::var_os("NOVA_REDUCED_MOTION").is_some(),
            display: handle.clone(),
            drag: None,
            cursor: (0., 0.).into(),
            pressed_buttons: Default::default(),
            shortcut_keys: Default::default(),
            software_cursor: false,
            input_enabled: true,
            requested_vt: None,
            cursor_image: smithay::input::pointer::CursorImageStatus::default_named(),
            compositor: CompositorState::new::<Self>(handle),
            shell: XdgShellState::new::<Self>(handle),
            shelf: Default::default(),
            wallpaper: crate::wallpaper::Wallpaper::configured(),
            shm: ShmState::new::<Self>(handle, vec![]),
            seats,
            data_device: smithay::wayland::selection::data_device::DataDeviceState::new::<Self>(
                handle,
            ),
            space,
            output,
            keyboard,
            pointer,
            dirty: true,
            repaint: true,
            trace_frames: std::env::var_os("NOVA_TRACE_FRAMES").is_some(),
            session_events: std::env::var_os("NOVA_SESSION_EVENTS").is_some(),
            running: true,
            client_failed: false,
            client_finished: false,
            dispatch_pending: false,
        };
        state.resize_output(size);
        Ok(state)
    }

    pub fn resize_output(&mut self, size: Size<i32, Physical>) {
        if size.w <= 0 || size.h <= 0 {
            return;
        }
        let mode = Mode { size, refresh: 0 }; // Host presentation interval is unknown.
        self.set_output_mode(mode);
    }

    pub fn set_output_mode(&mut self, mode: Mode) {
        let previous = self.output.current_mode();
        self.output
            .change_current_state(Some(mode), None, None, None);
        self.output.set_preferred(mode);
        if let Some(old) = previous.filter(|old| *old != mode) {
            self.output.delete_mode(old);
        }
        self.cursor.x = self.cursor.x.clamp(0., f64::from(mode.size.w - 1));
        self.cursor.y = self.cursor.y.clamp(0., f64::from(mode.size.h - 1));
        self.dirty = true;
        self.repaint = true;
    }

    fn unmap_window(&mut self, window: &Window, root: &WlSurface) {
        let focused = self.keyboard.current_focus().as_ref() == Some(root);
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        if focused {
            self.end_drag();
        }
        self.space.unmap_elem(window);
        self.shelf.remove(window);
        if focused {
            let next = self
                .space
                .elements()
                .rev()
                .find(|window| !crate::minimize::state(window).is_some_and(|state| state.hidden))
                .cloned();
            self.focus_window(next.as_ref(), serial);
        }
        self.refresh_pointer_focus(serial, 0);
        self.dirty = true;
    }

    fn initial_window_position(&self, window: &Window) -> Point<i32, Logical> {
        let mut mapped = self.space.elements();
        if let Some(first) = mapped.next().filter(|_| mapped.next().is_none()) {
            if let (Some(bounds), Some(mode)) = (
                self.space.element_geometry(first),
                self.output.current_mode(),
            ) {
                let x = bounds
                    .loc
                    .x
                    .saturating_add(bounds.size.w)
                    .saturating_add(16);
                if x >= 0 && x.saturating_add(window.geometry().size.w) <= mode.size.w {
                    return (x, 0).into();
                }
            }
        }
        let offset = 24 * (self.space.elements().len() % 6) as i32;
        (offset, offset).into()
    }
}

impl CompositorHandler for App {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }
    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        // The only socket acceptor attaches ClientState to every client.
        &client
            .get_data::<ClientState>()
            .expect("Nova client registration invariant")
            .0
    }
    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if let Some(top) = self
            .shell
            .toplevel_surfaces()
            .iter()
            .find(|top| top.wl_surface() == &root)
            .cloned()
        {
            let window = self
                .space
                .elements()
                .find(|win| win.toplevel() == Some(&top))
                .cloned();
            let mapped = with_renderer_surface_state(&root, |state| state.buffer().is_some())
                .unwrap_or(false);
            match (window, mapped) {
                (Some(window), true) => {
                    window.on_commit();
                    if &root == surface {
                        self.apply_resize_commit(&window);
                    }
                }
                (Some(window), false) => self.unmap_window(&window, &root),
                (None, true) => {
                    let window = Window::new_wayland_window(top.clone());
                    window.on_commit();
                    let first_window = self.space.elements().next().is_none();
                    let position = self.initial_window_position(&window);
                    self.space.map_element(window.clone(), position, false);
                    self.shelf.add(window.clone());
                    if first_window && self.input_enabled {
                        self.focus_window(
                            Some(&window),
                            smithay::utils::SERIAL_COUNTER.next_serial(),
                        );
                    }
                    self.start_opening(&window);
                    if self.session_events {
                        eprintln!("nova-window-mapped");
                    }
                }
                _ => {}
            }
            if surface == &root && !top.is_initial_configure_sent() {
                top.send_configure();
            }
        }
        self.dirty = true;
    }
    fn destroyed(&mut self, _: &WlSurface) {
        self.dirty = true;
    }
}
impl XdgShellHandler for App {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.shell
    }
    fn new_toplevel(&mut self, _: ToplevelSurface) {}
    fn minimize_request(&mut self, top: ToplevelSurface) {
        self.minimize_toplevel(&top, smithay::utils::SERIAL_COUNTER.next_serial());
    }
    fn toplevel_destroyed(&mut self, top: ToplevelSurface) {
        let window = self
            .space
            .elements()
            .find(|window| window.toplevel() == Some(&top))
            .cloned();
        if let Some(window) = window {
            self.unmap_window(&window, top.wl_surface());
        }
    }
    fn move_request(&mut self, top: ToplevelSurface, seat: WlSeat, serial: Serial) {
        self.begin_drag(top, seat, serial, None);
    }
    fn resize_request(
        &mut self,
        top: ToplevelSurface,
        seat: WlSeat,
        serial: Serial,
        edge: smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge,
    ) {
        self.begin_drag(top, seat, serial, Some(edge));
    }
    fn new_popup(&mut self, popup: PopupSurface, _: PositionerState) {
        popup.send_popup_done();
    }
    fn grab(&mut self, _: PopupSurface, _: WlSeat, _: Serial) {}
    fn reposition_request(&mut self, popup: PopupSurface, _: PositionerState, _: u32) {
        popup.send_popup_done();
    }
}
impl ShmHandler for App {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}
impl BufferHandler for App {
    fn buffer_destroyed(&mut self, _: &WlBuffer) {}
}
impl SeatHandler for App {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;
    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seats
    }
    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        smithay::wayland::selection::data_device::set_data_device_focus(
            &self.display,
            seat,
            focused.and_then(Resource::client),
        );
    }
    fn cursor_image(&mut self, _: &Seat<Self>, image: smithay::input::pointer::CursorImageStatus) {
        self.cursor_image = image;
        self.dirty |= self.software_cursor;
    }
}

pub fn frame_done(surface: &WlSurface, time: u32) {
    for callback in take_frames(surface) {
        callback.done(time);
    }
}

pub fn take_frames(
    surface: &WlSurface,
) -> Vec<smithay::reexports::wayland_server::protocol::wl_callback::WlCallback> {
    let mut callbacks = Vec::new();
    with_surface_tree_downward(
        surface,
        (),
        |_, _, _| TraversalAction::DoChildren(()),
        |_, states, _| {
            callbacks.append(
                &mut states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .current()
                    .frame_callbacks,
            );
        },
        |_, _, _| true,
    );
    callbacks
}
delegate_compositor!(App);
delegate_shm!(App);
delegate_xdg_shell!(App);
delegate_seat!(App);
impl OutputHandler for App {}
delegate_output!(App);
