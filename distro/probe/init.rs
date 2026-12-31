//! PID 1 of the disposable firmware/boot-path probe; the live image uses systemd.
use std::{
    ffi::{c_char, c_int, c_ulong, c_void, CStr},
    fs,
    io::{self, Write},
    thread,
};

extern "C" {
    fn mount(
        source: *const c_char,
        target: *const c_char,
        kind: *const c_char,
        flags: c_ulong,
        data: *const c_void,
    ) -> c_int;
}

fn mount_guest_fs(kind: &CStr, target: &CStr) -> io::Result<()> {
    // Linux mount(2); both C strings outlive the call. No device is opened.
    let result = unsafe {
        mount(
            kind.as_ptr(),
            target.as_ptr(),
            kind.as_ptr(),
            1,
            std::ptr::null(),
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn main() -> io::Result<()> {
    if std::process::id() != 1 {
        return Err(io::Error::other("This probe runs only as init in the VM"));
    }
    mount_guest_fs(c"proc", c"/proc")?;
    mount_guest_fs(c"sysfs", c"/sys")?;
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")?;
    println!("nova-linux boot-path probe; kernel {}", kernel.trim());
    if fs::metadata("/sys/firmware/efi").is_ok() {
        println!("NOVA_BOOT_OK uefi");
    } else {
        return Err(io::Error::other("missing guest EFI sysfs"));
    }
    io::stdout().flush()?;
    loop {
        thread::park();
    }
}
