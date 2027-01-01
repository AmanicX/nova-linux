# Changelog

## Unreleased — foundation bring-up

* Added a locked Rust workspace and a Smithay/EGL nested compositor with an event-driven frame loop and an independent xdg/shm test client.
* Added a rootless x86-64 UEFI probe ISO builder, a guest Rust PID 1 diagnostic and a diskless QEMU boot test for combined or split OVMF images.
* Added an archiso live-console profile generator with a non-administrator account and NetworkManager. Kept privileged image assembly out of the host workflow.
* Recorded architectural decisions, native design contract, security boundaries, release gates and handover; added local test entry points and CI definitions.
* Built the locked systemd live-console ISO offline in a disposable VM and passed two actual UEFI boots with active tty1 UID 1000, locked root, DHCP/DNS and no failed units.
* Added native output/seat advertisement, input focus, stacking, client-authorized move/resize, immediate destroy/unmap cleanup, damage tracking and paced frames. Private-X tests verify post-resize pixels and idle submissions.
* Added an optional single-output DRM/libseat/Pixman fallback and software cursor. Guest tests passed native keyboard, dragging, resize and actual enlarged scanout pixels as UID 1000.
* Added an optional integrated compositor/Foot image profile with recovery-console fallback, package-input lock and signed-input fetch helper. Caught and fixed Archiso's custom-binary permission stripping; corrected image acceptance is still running.
* Added the `nova-motion` shared analytical spring core and seven tests. Renderer/window-transition integration remains unfinished.
* Connected shared window-opening motion to nested GLES and native DRM/Pixman. Verified intermediate positions, settling, input after settling and reduced-motion suppression; idle redraw tests still pass.
* Added PNG export of verified guest scanout captures and saved real Nova screenshots in `~/os-demos`.
* Moved multi-OS app support after installation and kept the Store, File Manager and other native applications in the final application milestone.
* Added a bounded local Xcursor import path, named raster cursors with hotspots, animated frame pacing and Wayland cursor-shape support on the native backend. The ArcStarry artwork is private build input.
* Implemented Wayland minimize and keyboard restore, with shared spring transforms, immediate focus handoff, and VM scanout checks for the same window before hiding and after restoration.
* Renamed the project and live-image branding to `nova-linux`, including the live system identity, GRUB, sign-in console, boot probe and nested compositor window title.
* Added a shared window shelf with one button per mapped window when space permits. Buttons focus or restore their windows and supply minimize targets to the existing motion engine.
* Added optional local PNG wallpaper staging and output-filling rendering on both backends. The local desktop build uses the supplied wallpaper and ArcStarry cursor; both assets stay out of source control.
* Passed two OVMF boots each for the branded console and desktop images. Desktop testing verified themed wallpaper/cursor scanout, shelf click-to-restore and keyboard input after restoration.
* Pruned superseded local ISO, VM disk and test payload artifacts, keeping boot logs, current test images and exported screenshots.
* Added a 200 ms window close fade driven by the existing lifecycle spring. Both renderers retain the last composed surface elements while the window leaves the shelf and input routing immediately. Reduced motion skips the fade. Native VM scanout verified the fade, and the rebuilt desktop ISO passed two OVMF boots.
* Fixed the Foundation CI nested job by installing X11/Mesa runtime dependencies explicitly, isolating the Xvfb display and reporting compositor startup logs on failure. The corrected workflow passed both jobs.
* Fixed VT shortcut handling and restored scanout and keyboard focus after returning from a text console. Extended integration coverage for guest VT handoff, client death during a drag and shelf relocation after resizing a nested output.
* Native input now forwards only the first press and final release of a key or button across the seat. The DRM guest test removes and reconnects a USB mouse during a drag and a USB keyboard while Shift is held, then verifies the same window can receive input.
* The native software backend now follows live preferred mode changes on its selected connector. The new scanout is prepared before the mode commit, and the old buffers stay alive until the page flip. The DRM VM test resizes the virtual display, checks the new Wayland mode, and restores the same window from the relocated shelf.
* Added a private-X regression test proving that a window cannot move using another Wayland client's live button serial.
* Added Galculator to the signed live-image package lock. The graphical image opens it next to Foot when they fit, and either app can remain open after the other closes.
* Added native EGL/GLES rendering into GBM scanout buffers, with automatic Pixman fallback when GPU startup fails. Both renderers share the desktop scene, and the accelerated path submits its framebuffers without copying rendered pixels through the CPU.
