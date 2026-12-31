//! Shared, unprivileged client socket registration for both output backends.
use crate::protocol::{App, ClientState};
use smithay::{
    reexports::{
        calloop::{generic::Generic, EventLoop, Interest, Mode, PostAction},
        wayland_server::Display,
    },
    wayland::socket::ListeningSocketSource,
};
use std::{error::Error, ffi::OsString, os::fd::AsFd, sync::Arc};

/// A test/developer may explicitly start one supervised child after `--`.
/// Only that child receives the nested/native socket name.
pub fn launch_client(name: OsString, events: &EventLoop<App>) -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args_os()
        .skip_while(|arg| arg != "--")
        .skip(1)
        .collect();
    if arguments.is_empty() {
        return Ok(());
    }
    let mut child = std::process::Command::new(&arguments[0])
        .args(&arguments[1..])
        .env("WAYLAND_DISPLAY", name)
        .env_remove("WAYLAND_SOCKET")
        .env_remove("DISPLAY")
        .spawn()?;
    let (ping, source) = smithay::reexports::calloop::ping::make_ping()?;
    let result = Arc::new(std::sync::Mutex::new(None));
    let callback_result = result.clone();
    events.handle().insert_source(source, move |_, _, app| {
        app.client_failed = !matches!(callback_result.lock().ok().as_deref(), Some(Some(true)));
        app.client_finished = true;
        app.dirty = true;
    })?;
    std::thread::spawn(move || {
        let success = child.wait().is_ok_and(|status| status.success());
        if let Ok(mut result) = result.lock() {
            *result = Some(success);
        }
        ping.ping();
    });
    Ok(())
}

pub fn attach(
    display: &mut Display<App>,
    events: &EventLoop<App>,
) -> Result<OsString, Box<dyn Error>> {
    let mut handle = display.handle();
    let socket = ListeningSocketSource::new_auto()?;
    let name = socket.socket_name().to_owned();
    events.handle().insert_source(socket, move |stream, _, _| {
        if let Err(error) = handle.insert_client(stream, Arc::new(ClientState::default())) {
            eprintln!("Could not accept Wayland client: {error}");
        }
    })?;
    let poll_fd = display.as_fd().try_clone_to_owned()?;
    events.handle().insert_source(
        Generic::new(poll_fd, Interest::READ, Mode::Level),
        |_, _, app| {
            app.dispatch_pending = true;
            Ok(PostAction::Continue)
        },
    )?;
    Ok(name)
}
