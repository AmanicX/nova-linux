# Milestones and acceptance gates

Statuses: **Not started**, **In progress**, **Implemented** (code exists), **Tested** (specified checks ran), **Verified** (all acceptance evidence reviewed), **Blocked**. A passing subtest does not close a phase.

| Phase | Status | Exit gate |
|---|---|---|
| 0 Architecture | Implemented | Document layer ownership, dependency and licensing gates, security boundaries, design, workspace, tests and handover. Validate build from a second clean environment. |
| 1 Boot foundation | Tested | Two independent OVMF/KVM boots passed tty1 UID 1000, locked root, systemd, NetworkManager DHCP/DNS and zero failed units. Image checksum, 189-package build lock and logs recorded in `PROJECT_STATUS.md`. |
| 2 Compositor | Tested | Native virtio DRM/libseat guest test passed UID 1000, keyboard/pointer, xdg move/resize, post-page-flip callbacks and scanout pixels. Private-X input tests also pass. XWayland is explicitly unsupported, not silently substituted. |
| 3 Rendering/motion | In progress | Opening, closing and minimize/restore share one engine. The GLES/GBM path has a Pixman fallback. GPU coverage beyond the initial VM path, rounded corners, shadows and frosted fallback remain open. |
| 4 Core desktop | In progress | A window shelf is implemented. Launch a real app from the shell, receive notifications, operate quick settings and switch workspaces. |
| 5 Layouts | Not started | Three layouts switch with live clients, revert failed preview, preserve per-style settings and share verified motion traces. Supported menus follow focus. |
| 6 Theme engine | Not started | Switch charcoal/cream, accent, solid/glass live; import validated data and edit it in Theme Studio. |
| 7 Settings | Not started | The native Settings application writes and reads back supported system and desktop preferences. |
| 8 Installer/hardware | Not started | Boot a graphical live session, confirm storage plan, install on disposable disks and boot installed system. Validate driver choices on hardware. |
| 9 Reliability | Not started | Boot previous kernel/root after interrupted update; test recovery, backups, accessibility and performance. |
| 10 Multi-OS app support | Not started | Start after a verified installation. Validate isolated Linux providers through Novaline, Wine/Proton and Android independently. |
| 11 Store, File Manager and other native apps | Not started | Final application milestone. Validate real file operations, backend-connected Store transactions and additional native app functions. |
| 12 Alpha | Not started | Signed release artifacts, corresponding source/licenses, clean rebuild instructions, known issues, support matrix and bug reporting available. |
