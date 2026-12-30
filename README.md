# Nova OS

A Linux desktop operating system in early bring-up. A systemd live-console ISO now passes two UEFI VM boots, including an unprivileged login and DHCP/DNS. The custom Rust Wayland compositor runs nested and has an experimental direct DRM software fallback. There is no installable, production-ready Nova desktop yet.

## Try the compositor

On a Linux graphical session with a Rust toolchain, C compiler, pkg-config, Mesa/EGL, libxkbcommon, Wayland development files, wayland-scanner and wayland-protocols:

```sh
cargo build --locked
scripts/test-nested
cargo run --locked --bin nova-compositor
```

The last command opens a host window and prints its new `WAYLAND_DISPLAY`. Set that variable **for the test client only** in a second terminal. Windows have input focus, stacking and client-requested movement/resizing. The smoke test supplies its own native client, enforces a timeout and removes its private socket directory. Closing the host window ends the nested server. Do not select this compositor as a host login session.

`scripts/test-input` additionally needs Xvfb, xauth, xdotool and X11 development headers. All synthetic input stays inside its private virtual X server. It checks keyboard focus, xdg move/resize, stale serial rejection, actual rendered pixels and idle frame submissions.

Nova's shared opening motion runs on both the nested and native backends. Launch the compositor with `NOVA_REDUCED_MOTION=1` to skip it. This is a compositor preference override; there is no Settings UI for it yet.

Use `Super+M` to minimize the focused window and `Super+Shift+M` to restore the most recently minimized window. Clients can also minimize through the standard Wayland request. The fallback animation travels toward the bottom edge until a shell supplies an application icon.

## Test boot without installing anything

On x86-64 Linux, provide a trusted EFI-capable kernel with initrd, gzip and EFI support. The rootless builder requires rustc with a GNU target/static libc, GRUB EFI modules, GNU findutils, bsdtar, gzip, dosfstools, mtools and xorriso.

```sh
scripts/build-probe-iso /path/to/vmlinuz
scripts/test-probe-vm build/nova-uefi-probe.iso /path/to/OVMF_CODE.fd --vars /path/to/OVMF_VARS.fd
```

The second command needs QEMU. It boots the image using software emulation, no guest disk or NIC, and waits for a guest-generated serial marker. The probe mounts only guest procfs and sysfs. It is unsigned development media for an unprovisioned virtual firmware environment.

For the separate live image, generate the profile from Arch's `archiso` baseline (developed against archiso 92):

```sh
mkdir -p build
scripts/prepare-live-profile build/live-profile
```

The destination must not exist. **Inside a disposable Arch builder VM only**, build from that generated directory with `mkarchiso -v -w /var/tmp/nova-work -o /var/tmp/nova-out /path/to/live-profile`. This requires a current Arch keyring, trusted mirrors and free space for the package cache, guest root and ISO. No installer is included. The intended login is an unprivileged `nova` user on the live VM's tty1.

## Offline live-image and native-output tests

On the Arch development host, `scripts/build-live-vm` automates the guest builder. It accepts only the signature-verified Arch 2026.12.01 ISO and checks package inputs against `distro/live/inputs.lock`. All matching packages **and detached signatures** must be in the local cache; `NOVA_CACHE_DIR` and `NOVA_SYNC_DIR` can select archived copies. It will not install anything on the host.

```sh
scripts/build-live-vm /path/to/archlinux-2026.12.01-x86_64.iso /path/to/iso.sig
scripts/test-live-vm /path/to/nova-live.iso /path/to/combined-OVMF.fd
scripts/test-drm-vm /path/to/nova-console-dev.iso /path/to/combined-OVMF.fd
```

After building a compositor-enabled image, `scripts/test-live-vm --desktop --screenshots "$HOME/os-demos" IMAGE FIRMWARE` types into the guest's Foot terminal on two independent boots and exports their scanout captures. `scripts/test-drm-vm --screenshots "$HOME/os-demos" CONSOLE_IMAGE FIRMWARE` exports native test-window captures using the console-only image. PNG export uses FFmpeg and creates a separate folder per run.

### Personal cursor theme

For a local graphical ISO, pass `NOVA_CURSOR_ARCHIVE=/path/to/xcursor-theme.zip` to `scripts/build-live-vm` along with the compositor binary. The builder extracts raster data into a private build directory and enables the theme for Nova and its clients. It does not install a theme on the host or add the artwork to source control. `scripts/test-live-vm --desktop --local-cursor` checks for the themed pointer in the guest. The bundled development default remains available when no archive is provided; distribute a third-party cursor only after checking its license.

The first two require QEMU with KVM and OVMF. The native compositor test also needs libseat, libinput, libudev, Pixman development files and QEMU's virtio-vga/gpu modules. It supplies compiled compositor/client binaries and runtime libraries on a **separate read-only test ISO**, not as an installed Nova package. Device access in the guest uses libseat/logind as `nova`; software rendering is intentional for initial KMS bring-up.

If the VM/X tools are absent on this Arch host, `scripts/prepare-test-tools` extracts signature-checked official packages under ignored `build/test-tools/`. Use the environment exports it prints, including `QEMU_MODULE_DIR`; nothing is installed into `/usr`. This test convenience is not a Nova package provider or general-purpose package manager.

## Continue development

Read [project status](PROJECT_STATUS.md), [roadmap](ROADMAP.md), [architecture](ARCHITECTURE.md), [dependency decisions](docs/decisions/0001-bootstrap.md), [design](docs/design-system.md) and [test gates](docs/testing.md). Source and product status are tracked separately from local image artifacts under `build/`.
