use crate::protocol::App;
use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, ButtonState, Event, InputBackend, InputEvent, KeyState,
        KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
    },
    desktop::Window,
    input::{
        keyboard::{keysyms, FilterResult},
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
    },
    utils::{Logical, Point, Serial, SERIAL_COUNTER},
};

const PRIMARY_BUTTON: u32 = 0x110;

impl App {
    pub fn shelf_window_at(&self, point: Point<f64, Logical>) -> Option<&Window> {
        let mode = self.output.current_mode()?;
        self.shelf.window_at(point, mode.size.to_logical(1))
    }

    pub fn refresh_pointer_focus(&mut self, serial: Serial, time: u32) {
        if self.input_enabled && !self.pointer.is_grabbed() {
            self.pointer_focus(serial, time);
        }
    }

    pub fn focus_window(&mut self, window: Option<&Window>, serial: Serial) {
        if let Some(window) = window {
            self.space.raise_element(window, false);
            self.dirty = true;
        }
        for mapped in self.space.elements() {
            if mapped.set_activated(Some(mapped) == window) {
                if let Some(top) = mapped.toplevel() {
                    top.send_pending_configure();
                }
            }
        }
        let focus = window
            .and_then(Window::toplevel)
            .map(|top| top.wl_surface().clone());
        self.keyboard.clone().set_focus(self, focus, serial);
    }

    fn pointer_focus(&mut self, serial: Serial, time: u32) {
        self.dirty |= self.software_cursor;
        let location = self.cursor;
        let focus = self
            .visual_surface_under(location)
            .map(|(_, surface, origin)| (surface, origin));
        let pointer = self.pointer.clone();
        pointer.motion(
            self,
            focus,
            &MotionEvent {
                location,
                serial,
                time,
            },
        );
        pointer.frame(self);
    }

    pub fn input<I: InputBackend>(&mut self, input: InputEvent<I>) {
        if !self.input_enabled {
            return;
        }
        let serial = SERIAL_COUNTER.next_serial();
        let pointer = self.pointer.clone();
        match input {
            InputEvent::Keyboard { event } => {
                let pressed = event.state() == KeyState::Pressed;
                let key = event.key_code();
                let requested = self.keyboard.clone().input::<i32, _>(
                    self,
                    key,
                    event.state(),
                    serial,
                    event.time_msec(),
                    |app, mods, keys| {
                        if !pressed && app.shortcut_keys.remove(&key) {
                            return FilterResult::Intercept(0);
                        }
                        let symbol = keys.modified_sym().raw();
                        if pressed && mods.logo && matches!(symbol, keysyms::KEY_m | keysyms::KEY_M)
                        {
                            let action = if !app.shortcut_keys.insert(key) {
                                0
                            } else if mods.shift {
                                -2
                            } else {
                                -1
                            };
                            return FilterResult::Intercept(action);
                        }
                        if app.software_cursor && pressed && mods.ctrl && mods.alt {
                            // XKB may translate Ctrl+Alt+Fn to a dedicated VT keysym.
                            let vt = match symbol {
                                keysyms::KEY_F1..=keysyms::KEY_F12 => symbol - keysyms::KEY_F1 + 1,
                                keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12 => {
                                    symbol - keysyms::KEY_XF86Switch_VT_1 + 1
                                }
                                _ => 0,
                            };
                            if vt > 0 {
                                return FilterResult::Intercept(if app.shortcut_keys.insert(key) {
                                    vt as i32
                                } else {
                                    0
                                });
                            }
                        }
                        FilterResult::Forward
                    },
                );
                match requested {
                    Some(-1) => {
                        let focused = self.keyboard.current_focus();
                        let top = self
                            .shell
                            .toplevel_surfaces()
                            .iter()
                            .find(|top| Some(top.wl_surface()) == focused.as_ref())
                            .cloned();
                        if let Some(top) = top {
                            self.minimize_toplevel(&top, serial);
                        }
                    }
                    Some(-2) => self.restore_last_minimized(serial),
                    Some(vt) if vt > 0 => self.requested_vt = Some(vt),
                    _ => {}
                }
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let Some(mode) = self.output.current_mode() else {
                    return;
                };
                let location = event.position_transformed(mode.size.to_logical(1));
                self.cursor = location;
                self.dirty |= self.software_cursor;
                if !self.drag_motion(location) {
                    self.pointer_focus(serial, event.time_msec());
                }
            }
            InputEvent::PointerMotion { event } => {
                let Some(mode) = self.output.current_mode() else {
                    return;
                };
                let moved = self.cursor + event.delta();
                self.cursor = (
                    moved.x.clamp(0., f64::from(mode.size.w - 1)),
                    moved.y.clamp(0., f64::from(mode.size.h - 1)),
                )
                    .into();
                self.dirty |= self.software_cursor;
                if !self.drag_motion(self.cursor) {
                    self.pointer_focus(serial, event.time_msec());
                }
            }
            InputEvent::PointerButton { event } => {
                let changed = match event.state() {
                    ButtonState::Pressed => self.pressed_buttons.insert(event.button_code()),
                    ButtonState::Released => self.pressed_buttons.remove(&event.button_code()),
                };
                if !changed {
                    return;
                }
                if event.button_code() == PRIMARY_BUTTON {
                    if event.state() == ButtonState::Pressed && !pointer.is_grabbed() {
                        if let Some(window) = self.shelf_window_at(self.cursor).cloned() {
                            self.shelf.pressed = Some(window);
                            return;
                        }
                    } else if event.state() == ButtonState::Released {
                        if let Some(window) = self.shelf.pressed.take() {
                            if self.shelf_window_at(self.cursor) == Some(&window) {
                                if crate::minimize::state(&window).is_some_and(|state| state.hidden)
                                {
                                    self.restore_window(&window, serial);
                                } else {
                                    self.focus_window(Some(&window), serial);
                                }
                            }
                            return;
                        }
                    }
                }
                if event.state() == ButtonState::Pressed && pointer.grab_start_data().is_none() {
                    let window = self
                        .visual_surface_under(self.cursor)
                        .map(|(window, _, _)| window.clone());
                    if let Some(window) = &window {
                        self.stop_opening_at_current_position(window);
                    }
                    self.focus_window(window.as_ref(), serial);
                    self.pointer_focus(serial, event.time_msec());
                }
                pointer.button(
                    self,
                    &ButtonEvent {
                        button: event.button_code(),
                        state: event.state(),
                        serial,
                        time: event.time_msec(),
                    },
                );
                pointer.frame(self);
                self.drag_button(event.button_code(), event.state());
                if self.drag.is_none() {
                    self.pointer_focus(SERIAL_COUNTER.next_serial(), event.time_msec());
                }
            }
            InputEvent::PointerAxis { event } => {
                let mut frame = AxisFrame::new(event.time_msec()).source(event.source());
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let steps = event.amount_v120(axis);
                    let amount = event.amount(axis).or_else(|| steps.map(|n| n * 15. / 120.));
                    if let Some(value) = amount {
                        frame = frame.value(axis, value);
                    }
                    if let Some(value) = steps {
                        frame = frame.v120(axis, value.round() as i32);
                    }
                }
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }
    }

    pub fn leave_host(&mut self) {
        self.end_drag();
        if self.shelf.pressed.take().is_some() {
            self.pressed_buttons.remove(&PRIMARY_BUTTON);
        }
        self.shortcut_keys.clear();
        let keyboard = self.keyboard.clone();
        self.focus_window(None, SERIAL_COUNTER.next_serial());
        for key in keyboard.pressed_keys() {
            keyboard.input::<(), _>(
                self,
                key,
                KeyState::Released,
                SERIAL_COUNTER.next_serial(),
                0,
                |_, _, _| FilterResult::Forward,
            );
        }
        let pointer = self.pointer.clone();
        for button in std::mem::take(&mut self.pressed_buttons) {
            pointer.button(
                self,
                &ButtonEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: 0,
                    button,
                    state: ButtonState::Released,
                },
            );
        }
        pointer.motion(
            self,
            None,
            &MotionEvent {
                location: pointer.current_location(),
                serial: SERIAL_COUNTER.next_serial(),
                time: 0,
            },
        );
        pointer.frame(self);
    }
}
