# nova-linux project status

**Current:** Phases 1 (boot) and 2 (basic compositor) are **Tested**. Phase 3 (rendering and motion) is in progress. Opening, closing and shelf minimize/restore share one motion engine. The next gate is native session and device reliability. Settings and the installer are still ahead. The latest VM evidence is at the end of this file; earlier entries are historical.

| Component | Local result |
|---|---|
| Rust workspace | Workspace rustfmt, all-feature Clippy (`--all-targets -- -D warnings`) and 12 unit tests passed with Arch Rust 1.100.1: five compositor/input/resize tests and seven shared spring tests. An optimized DRM compositor build is about 8.8 MiB. |
| Nested compositor | Native-host smoke and private-X input tests passed, including output/seat advertisement, configure ordering, shm frames, keyboard focus, client-initiated move/resize, stale serial rejection, actual framebuffer pixels and zero extra submissions in a 500 ms idle window. |
| Boot probe | `scripts/build-probe-iso /usr/lib/modules/7.3.9-arch1-1/vmlinuz` produced `build/nova-uefi-probe.iso` (SHA-256 `172a995b4e3ad3aeb613cacf8f5ad50717c25817ccc16920945411de8852a8b6`, for this local build only). xorriso reported UEFI El Torito; initramfs inspection found `/init` and character device `/dev/console` 5:1. |
| Firmware/guest | `scripts/test-probe-vm` reached `NOVA_BOOT_OK uefi` under QEMU 11.2.0, q35/TCG, 512 MiB, no disk or NIC, with both combined OVMF and split CODE + private VARS. Guest verified PID 1, read the kernel release from procfs and checked EFI sysfs. |
| General live image | `build/live-build.CsVsSnjA/nova-live.iso` passed two UEFI/KVM boots with real login, services and guest DHCP/DNS. See checksums/log paths below. A separate firstboot-broken initial artifact is retained as failure evidence, not a usable release. |
| CI | Workflows defined; no remote CI execution claimed. |

**Environment:** QEMU was not host-installed. The local VM test used packages extracted into `/tmp/opencode/nova-vm-tools/root` after SHA-256 verification against local pacman sync metadata. This directory is ephemeral and is not a source dependency. No host package, bootloader or disk configuration was changed.

Current tooling is recreated under `build/test-tools/root`; use the PATH, library, firmware-data and module-directory exports from `scripts/prepare-test-tools`. `/tmp/opencode` was cleared by a restart. `cargo audit` and `cargo deny` are not installed; advisory/license auditing remains outstanding, not silently passed.

**Changed paths:** workspace `Cargo.toml`, `Cargo.lock`, `crates/nova-compositor/`; `distro/probe/init.rs`; build, profile and test commands in `scripts/`; `tests/xdg-frame.c`; `.github/workflows/check.yml`; root project documentation, `docs/`, `LICENSE`, `licenses/Smithay-MIT.txt` and `.gitignore`. Generated artifacts live under ignored `build/` and `target/`.

**Decisions:** Arch bootstrap; production host independent of foreign runtimes; Smithay with a nested backend first; one future motion engine for every layout. Read `ARCHITECTURE.md` before extending ownership boundaries.

## Continuation: live build and input bring-up

* Implemented `scripts/build-live-vm`, `distro/live/build-in-guest` and a 189-package `distro/live/inputs.lock`. Built an 889 MiB live-console ISO in a networkless KVM guest; guest pacman verified detached signatures. Initial artifact: `build/live-build.YIPkFOaK/nova-live.iso`, SHA-256 `e66ead49456fd7b1f4816591745bab60a2a885cfc24d0a2819392e598626b043`. This **initial image is faulty**: interactive firstboot waits for timezone selection. Corrected profile adds UTC/keymap, live-only firstboot condition, and prevents GPT auto-discovery of unrelated disks. Corrected build/testing in progress; do not mark Phase 1 passed from the initial ISO.
* Implemented native output advertisement, keyboard/pointer seat, input hit testing, focus/stacking, host-focus-loss cleanup, and client-serial-authorized xdg move/resize. Resize origin follows the buffer size actually committed by the client. `scripts/test-input` uses Xvfb exclusively: two clients each verified keyboard `A`, dragging, 96×96 → 144×128 resize, and the resulting framebuffer pixel at the enlarged window edge. It does not inject input into the user's desktop.
* Implemented output damage tracking, paced dirty frames and frame-submission tracing. Both nested integration modes observed zero extra submissions over a 500 ms idle window. This is a short automated idle check, not a latency/battery benchmark.
* Workspace Clippy with warnings denied, native-host smoke and private-X input test passed after these changes. One Rust resize constraint/anchor unit test passed. Remote CI remains unrun.
* Added `scripts/prepare-test-tools` to recreate extracted VM/X test tools under persistent ignored `build/test-tools`, with package hash/signature checks. Prior `/tmp/opencode` tools disappeared on reboot, which blocked the first resumption attempt.
* Next independent work: an optional DRM/libseat/software-renderer bring-up backend. It must not be launched against host hardware during development. Code under construction is not a verified backend.

**Next:** rerun the corrected live image's two actual UEFI boots, validate account/getty/services/DHCP/DNS and record logs; then run compositor clients on an output owned by Nova inside the guest. Read `TODO.md` and `KNOWN_ISSUES.md` before claiming phase completion.

## Corrected live image acceptance: passed

`build/live-build.CsVsSnjA/nova-live.iso`, SHA-256 `cd494e67ba5794e75c054df17810296687f0a15d71126ed8be3400366be95917`, built with `scripts/build-live-vm` from the signer-verified Arch 2026.12.01 ISO and committed `distro/live/inputs.lock`. Both `scripts/test-live-vm` boots passed under OVMF, q35/KVM, 2 GiB and a guest user-mode NAT NIC, **without a guest hard disk**:

* Logs: `build/live-test.8yfbiyf5/boot-1.log` and `boot-2.log`.
* Boot IDs: `6f528282-8470-440b-8566-903125b27cb9` and `0d54f382-2ad1-40d8-9668-9e7db3718d9b`.
* Guest proved UEFI sysfs, systemd PID 1, active NetworkManager, a DHCP lease from `10.0.2.2`, address `10.0.2.15/24`, DNS resolution of `archlinux.org`, locked root password, active tty1 `nova` session UID 1000, `is-system-running=running` and zero failed units.
* The test service was injected through VM firmware credentials, not included in the image. Its assertion failure path powers off with diagnostic output and no success marker.
* No telemetry, compositor, Store, installer or compatibility subsystem is claimed by this console milestone.

Continuation test discovery: the input test exposed a stale mapped-window entry between consecutive clients. `toplevel_destroyed` now unmaps immediately and clears focus/grab state, rather than waiting for the next rendered frame. The private-X input test passed again with both clients after that fix.

## Direct output bring-up

`cargo build --locked --features drm` and all-feature Clippy succeeded. `scripts/test-drm-vm` initially passed two native-client frame lifecycles on the guest's virtio-vga DRM output as UID 1000 (`build/drm-test.884msj6w/serial.log`). This used the software fallback, not nested rendering and not GPU acceleration. Binaries/runtime data were on an auxiliary test ISO, separate from the live-console OS.

The extended QMP input test is still being debugged: filtering the journal by the service name missed output after PAM moved processes into a session scope. The harness now streams a root-opened diagnostic log and retains all inputs/logs. Earlier optional-QEMU-module and executable-loader-mode failures were test harness issues and are fixed; their failed runs do not constitute output verification.

Most recent local Rust checks: all-feature Clippy and the resize constraint/anchor unit test passed. Private-X test passed after adding stale move-serial rejection checks. Current first-party source also registers a seat-local Wayland data-device protocol; no cross-host clipboard integration or complete file drag/drop implementation is claimed.

## Native input and scanout acceptance: passed

`scripts/test-drm-vm` passed the extended QMP test in `build/drm-test.e_lyxlpg/`. The guest ran Nova on its own virtio-vga output as UID 1000. Explicit virtio mouse/keyboard devices avoid the test setup's unreliable PS/2 input path. Libinput reported those actual devices; the client verified keyboard A, client-authorized dragging, resize configure/ack/new-buffer presentation and release.

`resized.ppm` is a 1280×800 QEMU scanout screenshot. It contained **19,702 pixels** matching the client's fill, greater than its original 96² area, confirming that the enlarged raster reached scanout. Serial log ends in `NOVA_INPUT_CHECK_OK`, `NOVA_DRM_CLIENT_OK` and `NOVA_DRM_OK`. No host input was injected. This does not certify physical input hardware, hotplug, VRR, latency or accelerated rendering.

## Integrated desktop-image work and motion math

* Optional `prepare-live-profile --desktop BINARY` embeds the compositor and starts it with the real Foot terminal from the unprivileged live tty1 session. A 210-package desktop input lock and `scripts/fetch-live-inputs` keep input retrieval separate from host installation. The native console profile remains separately buildable.
* Initial integrated image `build/live-build.BjkA4tzI/nova-live.iso` failed its terminal check: mkarchiso copied the custom binary as 0644. The guest remained in its recovery console. Explicit `file_permissions` plus a generator regression assertion fix that packaging error. Startup now logs to the live user's `.local/state/nova-session.log`. Rebuild and two-terminal-boot tests are in progress; do not recommend that initial image as a working graphical release.
* Added standalone, dependency-free `nova-motion` analytical scalar springs for underdamped, critical and overdamped regimes. Seven tests cover refresh-rate-independent sampling, position/velocity-continuous retargeting, derivative correctness, convergence, input validation, disabled-motion snapping and finite samples across extreme parameters/long pauses. **No window animation has been wired into the compositor yet.** This is the shared math core, not a claim of finished motion/effects.
* A fifth compositor unit test now verifies releasing held keys/buttons/modifiers on focus loss. Native code also gates input while its seat is inactive and requests VT switches through libseat; full VT handoff testing remains open.

Further local regression checks passed: a client abruptly disconnects after presenting, two later clients still render, and a smoke client unmaps/remaps the same xdg toplevel with a new buffer. Added the required `wl_surface.leave` listener to the test fixture after that new case exposed a test-client abort.

The first binary-permission-corrected integrated ISO is `build/live-build.FvTnUWow/nova-live.iso` (SHA-256 `c7499fb1f0f10605f1c19dbda4b0e785cbb10577075d624dd43a7e2840e4887b`). Boot 1 passed actual QMP typing into Foot and a `nova`-owned output file, with boot ID `baea6ff3-8df7-4149-8dfb-d86e31d25177`. Boot 2 missed the proof: process existence was insufficient as a window-readiness signal. This image has **not** passed the full two-desktop-boot gate. Latest code waits for a non-identifying map marker and focuses the first window, instead of typing blindly during startup. Logs for that failed repeat run: `build/live-test.f72py9gw`.

Background work at the time of this note: a rebuild/two-desktop-boot run, and local `cargo-audit` installation under `build/security-tools` followed by an advisory scan. New builder provenance exports were added after that rebuild began and still need their own run. Read completion notifications or retained logs before updating these claims.

## Verified desktop baseline and shared opening motion

* The first twice-tested graphical image is `build/live-build.xltZZXm1/nova-live.iso`, SHA-256 `04738a71472f8519f66d0fbdfce2a5c9b4b85cead6cdabc5bf3b606fd2d6aea2`. Both boots reached Nova/Foot and typed the user-owned proof file; see `build/tested-desktop.json` and `build/live-test._sf_3y6c/`. Earlier artifacts in this file retain failure evidence.
* `crates/nova-compositor/src/window_motion.rs` now applies shared, monotonic spring offsets to both rendering and hit testing. Clicking during opening hands the current position to the interaction. Motion is skipped with `NOVA_REDUCED_MOTION=1`. There is one implementation across backends.
* All 12 unit tests, all-feature Clippy, nested smoke with and without motion, private-X input, profile generation and `scripts/test-drm-vm` passed. Native guest trace `build/drm-test.sah7s7r2/serial.log` records intermediate offsets and settling to zero, followed by successful move/resize, keyboard input and screenshot-based scanout verification. This uses the software scanout fallback.
* Exported actual earlier terminal/resize screenshots and the motion-test captures to `/home/apex/os-demos/`; VM scripts now accept `--screenshots` for continuing exports.
* Cargo-audit completed with three unresolved transitive advisory warnings; see `docs/dependencies.md`.
* The motion-enabled ISO built with guest provenance and passed both UEFI boots. Both boots ran a command typed into Foot as `nova`, verified the user-owned output and passed networking/system checks. `build/nova-desktop-dev.iso` now points to `build/live-build.h7HCh7qY/nova-live.iso`, SHA-256 `ef73f55099075d466c6d16d9ae7cc73667f7758245ee4ebd6f40df176371fd36`. Boot IDs `041c4231-257d-4ff9-ae62-0d62c59c8c2a` and `c119e9c1-92ec-4551-a0a2-27337beb1eff` and full logs are recorded in `build/tested-desktop.json`. PNG captures from both boots are in `/home/apex/os-demos/live-desktop-live-test.jhcajpuw/`.

## Local cursor and minimize/restore

* Located the user's theme at `~/Downloads/Compressed/ArcStarry-cursors.zip`. The private image builder accepts it through `NOVA_CURSOR_ARCHIVE`, validated and staged 111 Xcursor names, and selects the result as `NovaLocal` for the live session. It is not installed on the host or tracked in Git. The archive has no included redistribution license.
* Native compositor now resolves named shapes, honors source hotspots, and uses cursor frame deadlines only for animated icons. Existing client-supplied surfaces and the fallback sprite still work. Rust tests cover malformed cursor dimensions/hotspots. The combined cursor/minimize ISO, `build/live-build.uMBoYEin/nova-live.iso` (SHA-256 `4e4f5d3a9523aea89c279fabbba6678c0eaa58f5bb51dd887350b5edda219c3f`), loaded ArcStarry and passed terminal input on two UEFI boots (`48f08571-475c-4e1a-8328-6e782b8b7a59` and `8deccd07-07b9-4911-b333-f0b82ab48d02`). `build/nova-desktop-dev.iso` points to this image. Actual live desktop captures are in `/home/apex/os-demos/live-desktop-live-test.e7omr2hl/`. All 13 Rust unit tests and all-feature Clippy passed.
* Wayland clients can minimize. `Super+M` minimizes the focused window; `Super+Shift+M` restores the most recent minimized client. Rendering shares scale and translation across backends. A shell icon can later provide the destination; the current fallback is the lower output center. Focus leaves the hidden window and returns on restore.
* QEMU DRM test `build/drm-test.9326erwy` passed keyboard/move/resize and verified zero window pixels after minimizing, then the same resized view and keyboard input after restoration. Screenshots were exported to `/home/apex/os-demos/native-motion-drm-test.9326erwy/`.
* Repeated the native test with ArcStarry itself (`build/drm-test.iojfdd7j`) and verified the themed arrow in the guest framebuffer. `/home/apex/os-demos/03-arcstarry-cursor.png` is the actual restored-window scanout from that run. Private-X also passed the reduced-motion minimize/restore framebuffer assertions.

## nova-linux branding, wallpaper and window shelf

* Branded the live system identity, GRUB menu, console, boot probe and nested compositor window as `nova-linux`. The probe passed under combined OVMF (SHA-256 `da4a3a97b0b71e5303427bf2d1bfb4a1cf2fee6e1945b7c8160a438a306f0429`). Two UEFI console boots passed with a branded `/etc/os-release`, unprivileged tty1 login, DHCP/DNS and no failed units. Console ISO: `build/live-build.mTriI5cv/nova-live.iso`, SHA-256 `7b693065a79fbadb403033cabbad9864423bfb043244c130fb11255a86378af0`; logs in `build/live-test.9pu7vpcn`.
* Added a shelf with a stable slot for each mapped window and shared hit targets for nested GLES and native Pixman. Minimize targets the window's button. Pointer restore and keyboard restore return window focus through the shared motion engine; private-X verified both paths with reduced motion. Generic icons and a single row are known limits; the keyboard shortcut still covers windows whose slots do not fit.
* Added bounded PNG decode and center-cropped rendering behind windows. The local image stages `~/Pictures/Wallpapers/29.png` and the ArcStarry theme. Assets and images are kept outside Git.
* The graphical ISO passed two independent UEFI boots with wallpaper scanout, ArcStarry, `Super+M`, the minimized shelf indicator, pointer restore, and proof text typed into the restored Foot window. An earlier run stopped on a Python test-harness name collision before the shelf test; the passing boots are `592f45fa-eddf-40ff-bad3-9faf7d560f33` and `741e7877-d234-4fd7-b76b-ba87dee20470`, with logs in `build/live-test.bkcega7s`. `build/nova-desktop-dev.iso` points to `build/live-build.q0EddAg7/nova-live.iso`, SHA-256 `2b93348087554a4b2d9a6524fd6bf04fcd83dd8bb8bcfae94682c4c743ad8f23`. Guest scanout PNGs are in `/home/apex/os-demos/live-desktop-live-test.bkcega7s/`.
* `cargo fmt --all --check`, default/all-feature Clippy with warnings denied, default/all-feature workspace tests (12/13 respectively), profile generation, private-X input, and a wallpaper-enabled nested smoke test passed. The first private-X shelf click was outside Xvfb's default 640×480 screen; the test now fits the nested window inside a larger private screen. `scripts/test-drm-vm` passed native move, resize, minimize, keyboard restore and ArcStarry loading in `build/drm-test.711r2n1g`; captures are in `/home/apex/os-demos/native-motion-drm-test.711r2n1g`.
* Changed the compositor, locked dependencies, live/profile and VM test scripts, probe, and project docs. The checkout's `build/` went from about 49 GiB to 2.3 GiB after pruning superseded ISOs, VM disks and disposable staging data. Historical logs, exported captures, and the verified desktop and console ISOs were kept.
* Next: add close transitions, then exercise VT handoff and native session/device edge cases. Accelerated output, the full desktop shell, Settings and the installer follow. Multi-OS support starts only after a verified installation; Store, File Manager and other native apps remain the final application milestone.

## Shared close transitions

* Both GLES and DRM/Pixman now compose windows through `crates/nova-compositor/src/window_scene.rs`. Closing fades the last composed surface elements using the opening spring and a 200 ms limit. It releases input and removes the shelf icon immediately, without reading back the framebuffer. Reduced motion skips the fade. Overlapping subsurfaces still blend individually.
* Updated the compositor's frame scheduling, window cleanup and supervised exit path. The nested test observes close settling and verifies zero additional submissions over 500 ms at idle. The reduced-motion private-X test verifies the lifecycle animation is skipped and window input, resize and shelf restore still work.
* Formatting, default and all-feature workspace Clippy and tests (12 default, 13 all-feature), profile generation and both nested integration runs passed.
* A supervised nested client exited cleanly with motion enabled and reduced. With motion enabled, the close settled before the compositor exited.
* `scripts/test-drm-vm` passed native keyboard, move, resize, minimize, restore and close. The VM scanout shows the restored window, a partially transparent close frame, and the same pixels cleared afterward. Logs are in `build/drm-test.izy9nb10`; PNGs are in `/home/apex/os-demos/native-motion-drm-test.izy9nb10/`. An earlier run captured the fade but compared the settled background to GLES's clear color; the test now compares to the same guest's minimized scanout.
* Rebuilt the desktop ISO and passed two OVMF boots (`a661ed86-3213-44f0-810c-7505eb1d7cd1`, `05e984eb-c413-417c-9fa7-42a0f66b323f`) with wallpaper, ArcStarry, shelf restore and Foot input. `build/nova-desktop-dev.iso` points to `build/live-build.MjOhMeIH/nova-live.iso`, SHA-256 `d76f539ed3a98bf4f389ecde69f4a63360b49e7da23adce82179b26e3955696a`. Logs are in `build/live-test.3y0k5_5w`; desktop scanout PNGs are in `/home/apex/os-demos/live-desktop-live-test.3y0k5_5w/`.
* Next: validate VT handoff, client death during a live grab, foreign-client move serials, output resizing and device removal. See `TODO.md` for the following rendering and desktop gates.

## Native VT handoff and Foundation CI

* GitHub Actions run `52980042504` failed when the nested compositor exited before publishing its socket. The boot probe, Rust checks and unit tests passed; the nested harness omitted the compositor error log. `.github/workflows/check.yml` now installs the X11 and Mesa runtime libraries explicitly and selects Xvfb for the smoke test. `scripts/test-nested` prints the compositor logs on failure. Run `52994145612` passed both jobs.
* `crates/nova-compositor/src/input.rs` now accepts the VT keysyms emitted by XKB for `Ctrl+Alt+Fn`. The first DRM attempt (`build/drm-test.swj45w94`) did not switch because only plain function keysyms were recognized. `crates/nova-compositor/src/drm.rs` clears held input on pause, forces fresh output damage on resume and returns focus to the previously focused window if it is still visible.
* The DRM VM test in `build/drm-test.bbn_vl6b` switched to tty2 and back to tty1, verified restored scanout, and proved the same client regained keyboard input. It also passed move, resize, minimize, restore and close. Actual scanout PNGs are in `/home/apex/os-demos/native-motion-drm-test.bbn_vl6b/`.
* The private-X test verifies the next two clients can drag after a client dies while holding a live grab. It also checks that resizing the nested output moves a minimized window's shelf button and that clicking the new location restores it. Formatting, default/all-feature Clippy and unit tests (12/13), profile generation, nested smoke and private-X input passed.
* Foundation run `52994967943` passed both jobs on the VT handoff commit, including the expanded private-X test. The rebuilt desktop ISO passed two OVMF boots with wallpaper, ArcStarry, shelf restore and Foot input. `build/nova-desktop-dev.iso` points to `build/live-build.DaTw9GvB/nova-live.iso`, SHA-256 `7be30736417ba7cbce97ec481a3bcafef99ccc23282945ebf78f89052a734a4a`. Boot logs are in `build/live-test.44kaco8j`; scanout PNGs are in `/home/apex/os-demos/live-desktop-live-test.44kaco8j/`.
* Next: test native device removal and native output mode changes, then check move serial isolation across clients. Direct GPU rendering and materials remain the next rendering gate.

## Native USB input hotplug

* `crates/nova-compositor/src/drm.rs` uses libinput's seat-wide counts to forward only the first press and final release of each key or button. This preserves the logical seat state when two devices hold the same control.
* `scripts/test-drm-vm` and `tests/input-check.h` remove the guest's USB mouse during a drag and its USB keyboard while Shift is held. The client observes the mouse release, the Shift release and cleared modifiers, then receives new input from each replacement device. The same window remains on screen. The full DRM suite passed in `build/drm-test.tzo8i0g8`; scanout PNGs are in `/home/apex/os-demos/native-motion-drm-test.tzo8i0g8/`.
* Formatting, default/all-feature Clippy and unit tests (12/13), private-X input, nested smoke and profile generation passed.
* The rebuilt desktop image passed two independent OVMF boots with wallpaper, ArcStarry, shelf restore and Foot input. The promoted `build/nova-desktop-dev.iso` points to `build/live-build.Bhpq8iKV/nova-live.iso`, SHA-256 `04ab7160342499e4bdefe948e384dabd8118c9eca6edf0a8bda4f7a6611eb64a`. Logs are in `build/live-test.nxvhuhz8`; scanout PNGs are in `/home/apex/os-demos/live-desktop-live-test.nxvhuhz8/`.
* Next: implement and test live native display mode changes, then verify move serial isolation across clients. USB input hotplug was tested on virtual hardware; monitor/GPU hotplug remains open.

## Live native mode changes

* `crates/nova-compositor/src/drm.rs` reprobes the selected connector when udev reports a change. It waits for the current page flip, prepares new framebuffers and a Pixman target, then commits the preferred mode. It advertises the new Wayland mode after the commit succeeds and holds the old framebuffers through the next page flip. `crates/nova-compositor/src/protocol.rs` updates the output geometry and clamps the pointer to the new bounds.
* `scripts/test-drm-vm` changes the virtual display size through QEMU's VNC endpoint on a private Unix socket. The guest receives a virtio display change, reports 1024×768 after starting at 1280×800, and shows the shelf on the new scanout. The fixture clicks the relocated button, then checks the restored window's bounds and keyboard input. The full DRM suite passed in `build/drm-test.mb87xtsz`; actual PNGs are in `/home/apex/os-demos/native-motion-drm-test.mb87xtsz/`. Earlier attempts with a guest EDID override did not change the virtio mode; the VNC fixture now waits for the resize acknowledgement.
* Formatting, default/all-feature Clippy and workspace tests (12/13), nested smoke, private-X input, and profile generation passed. Physical monitors, connector/GPU replacement and a user-facing mode picker remain open.
* A repeat DRM run passed in `build/drm-test.yk5vqx9u`. The rebuilt desktop ISO passed two OVMF boots with wallpaper, ArcStarry, shelf restore and terminal input. `build/nova-desktop-dev.iso` now points to `build/live-build.WyAKTu9q/nova-live.iso`, SHA-256 `bc5fecb969a3fb6e194c683755f0048331584f04106c37e6459a1c47c02c2a9c`. Boot logs are in `build/live-test.nwz4753l`; PNGs are in `/home/apex/os-demos/live-desktop-live-test.nwz4753l/`.
* Next: verify move serial isolation across clients before starting the native accelerated output path.

## Two-app desktop and move isolation

* The private-X regression test uses two independent Wayland connections. While the first client holds a pointer grab, the other client's move request is ignored. Framebuffer pixels and pointer motion confirm that the second window stayed put. The existing authorized move and resize tests still pass.
* The 285-package desktop lock adds Arch's signed Galculator package and its dependencies. The live profile starts Foot and Galculator as separate Wayland clients. Initial placement keeps them side by side when they fit; narrower outputs retain the existing cascade. Each has a shelf button. The console-only profile still has no graphical apps.
* `scripts/test-live-vm --two-apps` verified both apps on two OVMF boots. Galculator displayed `5` after QMP typed `2+3`, and Foot wrote its proof file after shelf restoration. Boot logs are in `build/live-test.soak7443`; actual scanout PNGs are in `/home/apex/os-demos/live-desktop-live-test.soak7443/`. `build/nova-desktop-dev.iso` points to `build/live-build.IywISlja/nova-live.iso`, SHA-256 `22787ef03a0da071ae8e4abc5dc13513367b73ac744ff1e5a0495090755614b2`.
* Formatting, default/all-feature workspace Clippy and tests (12/13), nested smoke, private-X input, profile generation, and the DRM guest suite (`build/drm-test.bkfcljok`) passed. Full GTK popup support remains open.
* Next: bring up a native accelerated output path and retain the tested software fallback.
