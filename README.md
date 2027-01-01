# nova-linux

A Linux desktop operating system in early bring-up. Development images boot in UEFI VMs with an unprivileged login and DHCP/DNS. The custom Rust Wayland compositor runs nested or on a single DRM output, with a GLES/GBM path and a Pixman fallback. There is no installer yet.

## Try the compositor

On a Linux graphical session with a Rust toolchain, C compiler, pkg-config, Mesa/EGL, libxkbcommon, Wayland development files, wayland-scanner and wayland-protocols:

```sh
cargo build --locked
scripts/test-nested
cargo run --locked --bin nova-compositor
```

The last command opens a host window and prints its new `WAYLAND_DISPLAY`. Set that variable **for the test client only** in a second terminal. Windows have input focus, stacking and client-requested movement/resizing. The smoke test supplies its own native client, enforces a timeout and removes its private socket directory. Closing the host window ends the nested server. Do not select this compositor as a host login session.

`scripts/test-input` additionally needs Xvfb, xauth, xdotool and X11 development headers. All synthetic input stays inside its private virtual X server. It checks keyboard focus, xdg move/resize, stale serial rejection, actual rendered pixels and idle frame submissions.

Opening, closing and minimize/restore share one motion engine across both backends. Closed windows fade out over 200 ms and stop receiving input immediately. Launch the compositor with `NOVA_REDUCED_MOTION=1` to skip the transitions. There is no Settings UI for this preference yet.

The native backend tries GLES/GBM at startup and falls back to Pixman if the device cannot initialize or scan out a GPU buffer. Set `NOVA_RENDERER=software` to force Pixman, or `NOVA_RENDERER=gpu` to fail rather than fall back. Use the native backend only in a disposable guest while it is in development.

Use `Super+M` to minimize the focused window toward its button in the bottom-left shelf. Click that button to restore the window, or use `Super+Shift+M` to restore the most recently minimized window. Clients can also minimize through the standard Wayland request.

The graphical live image opens Foot and Galculator together, side by side when they fit. Each window has its own shelf button. Closing one leaves the other running; closing both returns to the live console.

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

### Local wallpaper and cursor theme

Set `NOVA_WALLPAPER=/path/to/wallpaper.png` and `NOVA_CURSOR_ARCHIVE=/path/to/xcursor-theme.zip` when running `scripts/build-live-vm` with a compositor binary. These optional assets are copied into the local image. The compositor center-crops the PNG to fill the output, and uses its solid background when no PNG is supplied or it cannot be decoded. You can also set `NOVA_WALLPAPER` when launching the nested compositor directly. Keep personal artwork out of source control and public images unless you have redistribution rights.

Pass `--desktop --local-cursor --local-wallpaper` to `scripts/test-live-vm` to verify the themed pointer, wallpaper scanout and shelf restoration. Add `--screenshots "$HOME/os-demos"` to export the guest captures.

For GPU validation, add `--gpu --render-node /dev/dri/renderD128` to use QEMU's EGL-headless backend and a virgl virtual GPU. Use the host's available render node. The GPU run requires GLES/GBM in the guest and saves separate evidence without updating the verified ISO link.

The live and DRM tests require QEMU with KVM and OVMF. The DRM test also needs libseat, libinput, libudev, Pixman development files and QEMU's virtio-vga/gpu modules. It supplies compositor/client binaries and runtime libraries on a separate read-only test ISO. Device access in the guest uses libseat/logind as `nova`.

If the VM/X tools are absent on this Arch host, `scripts/prepare-test-tools` extracts signature-checked official packages under ignored `build/test-tools/`. Use the environment exports it prints, including `QEMU_MODULE_DIR`; nothing is installed into `/usr`.

## Continue development

Read [project status](PROJECT_STATUS.md), [roadmap](ROADMAP.md), [architecture](ARCHITECTURE.md), [dependency decisions](docs/decisions/0001-bootstrap.md), [design](docs/design-system.md) and [test gates](docs/testing.md). Source and product status are tracked separately from local image artifacts under `build/`.
