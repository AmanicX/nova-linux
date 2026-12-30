use crate::protocol::App;
use smithay::{
    backend::input::{ButtonState, KeyState},
    input::{
        keyboard::{FilterResult, Keycode},
        pointer::ButtonEvent,
    },
    reexports::wayland_server::Display,
    utils::SERIAL_COUNTER,
};

#[test]
fn losing_host_focus_releases_keys_buttons_and_modifiers() {
    let display = Display::<App>::new().expect("test display");
    let mut app = App::new(&display.handle(), (800, 600).into()).expect("test keyboard");
    let keyboard = app.keyboard.clone();
    // XKB keycodes are Linux evdev keycodes plus eight: Shift and A.
    for key in [42, 30] {
        keyboard.input::<(), _>(
            &mut app,
            Keycode::new(key + 8),
            KeyState::Pressed,
            SERIAL_COUNTER.next_serial(),
            0,
            |_, _, _| FilterResult::Forward,
        );
    }
    let pointer = app.pointer.clone();
    let left_button = 0x110; // BTN_LEFT from Linux input-event-codes.h.
    app.pressed_buttons.insert(left_button);
    pointer.button(
        &mut app,
        &ButtonEvent {
            serial: SERIAL_COUNTER.next_serial(),
            time: 0,
            button: left_button,
            state: ButtonState::Pressed,
        },
    );
    assert!(keyboard.modifier_state().shift);
    assert_eq!(keyboard.pressed_keys().len(), 2);
    app.leave_host();
    assert!(!keyboard.modifier_state().shift);
    assert!(keyboard.pressed_keys().is_empty());
    assert!(app.pressed_buttons.is_empty());
    assert!(!pointer.is_grabbed());
    assert!(keyboard.current_focus().is_none());
}
