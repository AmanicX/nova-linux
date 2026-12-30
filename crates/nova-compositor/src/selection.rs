//! Wayland selection stays inside this seat; no host clipboard bridge.
use crate::protocol::App;
use smithay::{
    delegate_data_device,
    input::Seat,
    wayland::selection::{
        data_device::{
            ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
        },
        SelectionHandler,
    },
};
use std::os::fd::OwnedFd;

impl SelectionHandler for App {
    type SelectionUserData = ();
}
impl DataDeviceHandler for App {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device
    }
}
impl ClientDndGrabHandler for App {}
impl ServerDndGrabHandler for App {
    // Nova does not currently initiate compositor-owned drag data transfers.
    fn send(&mut self, _: String, _: OwnedFd, _: Seat<Self>) {}
}
delegate_data_device!(App);
