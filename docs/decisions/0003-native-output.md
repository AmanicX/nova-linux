# ADR 3 — Native DRM software fallback before direct GPU rendering

**Accepted for bring-up.** One connected KMS output is selected on the active seat. Libseat/logind grants DRM/input access to the session user; the compositor never opens devices by elevating its own UID. Smithay owns the DRM surface/plane configuration and page-flip event handling. Libinput feeds the same focus, hit-testing and xdg interaction code as the nested Winit backend.

The initial backend uses a persistent Pixman image and two linear DRM dumb buffers. Changed scene regions are rendered into the persistent image; the full raster is copied into the free scanout buffer before committing. This is deliberately a correctness/fallback path, **not GPU acceleration** and not a performance target for premium effects. Native frame callbacks are collected at submission and completed when the corresponding page-flip event arrives, rather than when later client commits happen.

Only one output and software cursor are implemented. Client cursor surfaces honor the hotspot; named cursors currently share a basic default glyph. Pause events suspend input and stop DRM submissions; activation reacquires state. Multi-output, hotplug, hardware cursor, color, direct scanout and accelerated GBM/Vulkan paths remain open. A production session must not be enabled until session-loss, VT-switch, crash and device-removal behavior is tested.

Tests supply compiled binaries, their dynamic libraries and XKB data on a read-only auxiliary ISO to the existing live-console image. A PAM/logind session runs the compositor as `nova`, and independent libwayland clients submit shm buffers. The QMP extension injects input only into that VM. No host rendering device, filesystem export or network is attached to this native-output test.
