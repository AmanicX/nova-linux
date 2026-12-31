# nova-linux architecture

**Target:** x86-64 UEFI first. The shipping session will be a Wayland server, not an application running inside another desktop. During bring-up, run that server nested so that protocol and rendering failures leave the developer's session usable.

| Layer | Owner and boundary |
|---|---|
| Hardware | Distribution kernel, signed firmware packages, CPU microcode, DRM/KMS, Mesa, libinput. Match modaliases and kernel ABI to verified repository metadata. Unknown hardware gets diagnostics, not speculative driver installation. |
| System | systemd/logind manages seats and sessions; NetworkManager, PipeWire/WirePlumber, BlueZ, CUPS and UPower own their respective devices. PAM authenticates. LUKS2 encrypts; Btrfs snapshots support rollback; ext4 needs a separate previous-image recovery path. |
| nova-linux services | Per-user settings, appearance, application registry, notification and search services; narrow system services for host updates and storage. Version D-Bus interfaces; authorize each privileged method against the authenticated caller using Polkit. Async workers may report progress; only the owning service commits state. |
| Desktop | One compositor process owns scene, surfaces, hit testing, workspace membership, stacking and presentation clocks. Shell layout is replaceable. Only trusted shell surfaces may claim panel roles or publish minimize destinations; authenticate the shell connection at session startup. |
| Applications | Native toolkit bindings consume semantic tokens and motion preferences. Settings reads back actual service state; Store submits the same Novaline plans as the CLI. Shells and applications run without host administration rights. |

## Compositor and presentation

The nested backend uses Smithay protocol dispatch, calloop, shm imports, EGL/GLES and a Winit host window. Socket and protocol fds share the event loop with host window events. Damage tracking limits submissions after commits, destruction, resizing and host redraw. A frame deadline is scheduled while a window transition runs; idle windows do not generate animation frames.

Next: assign stable scene IDs and logical coordinates to mapped xdg toplevels. Map committed buffers only after configure/ack. Transform logical to output-local physical coordinates once at the renderer boundary. Maintain an output damage tracker including old and new bounds, shadows, blur sampling margins and buffer age. Drive callbacks from presentation; schedule additional frames only for outstanding damage, client callbacks or active motion. Bring up KMS/GBM/libseat after nested lifecycle tests. Add software rendering before making hardware acceleration a boot requirement. Direct scanout requires a compatible unobscured opaque fullscreen buffer and no sampling effect, capture or transform requiring composition.

## Motion and three shell layouts

Window state changes are immediate. Visual snapshots can outlive unmapping until a close animation finishes; they cannot receive input. Use a monotonic presentation timestamp, position and velocity to evaluate a damped spring. On interruption, sample both at the interruption time and use them as the next segment's initial conditions. Run interpolation once per output frame, not per input event. GPU transforms, clip radius and shadow use the same normalized progress. Reduced motion skips spatial travel; disabled motion commits the destination immediately.

Both backends build windows through the same scene code. A close uses the last composed surface elements and fades them to transparent without reading pixels back or keeping the window mapped. The current reduced-motion override skips the fade as well as spatial motion.

All shells submit the same `minimize(window, optional_icon_rect)` intent. Geometry is a uniform scale plus translation to the icon center. With no mapped icon, target the nearest configured panel edge. Restore retargets the same trajectory. Layout cannot select an effect or duration; there is no mesh warp. Test identical relative transforms at equal timestamps for all three layouts at 60 and 144 Hz.

* Taskbar layout: grouped windows, launcher, tray and clock in an edge panel.
* Menu-and-dock layout: focused app's exported menu model above, icon strip below. Native actions carry stable IDs, enabled state and accelerators; adapt D-BusMenu and action-group exports when available. Unexported menus stay in the client.
* Default layout: a narrow workspace rail groups windows by task; a separate command surface launches or switches without obscuring the active workspace.

Keep each layout's dimensions and placements in its own settings namespace. Preview against a copy, keep the previous confirmed configuration on disk, and revert on timeout, shell disconnect or restart. Atomic confirmation changes only the layout; client sockets, notifications, workspaces and user files stay owned by their original services.

## Novaline and compatibility

Use provider-qualified package IDs and a separate canonical application table. A curated publisher/AppStream binding may unify listings; names alone cannot. Record provider, version, runtime ID, permission grants and profile path per installation. The Store can show parallel installs distinctly.

Start with user Flatpak transactions, then a single read-only base image plus writable transaction root for each distribution runtime. Delegate resolution and package trust to pacman, APT or DNF **inside the matching runtime**. Resolve against pinned metadata, estimate space, download and verify before execution, lock the target runtime, journal intent, stage changes, and atomically switch the active root on success. Recover by inspecting the journal and active root; never rerun scripts blindly. Host upgrades use a different authority and recovery point. AUR gets ephemeral unprivileged builds after review; no host root, home mount or signing keys. Bubblewrap/namespaces restrict mounts and capabilities; containers share the kernel. Do not label a Wine prefix a sandbox. Broker file access and capture through portals, filter D-Bus, and grant individual audio/GPU capabilities.

Wine runners and prefixes are per app; Proton targets tested games. Waydroid starts on demand with explicit storage, sensor and network grants. Track tested application/runner/architecture tuples; unknown remains unknown. Anti-cheat, DRM, Google services, hardware integration and foreign-ISA binaries may prevent operation.

## Updates, installation and trust

Use disposable disk images and mature partitioning backends for installer development. Require a final plan naming target drive identity and affected partitions; revalidate that identity before writing. Evaluate Calamares modules before custom storage code. Host update slot/snapshot includes matching kernel, modules and boot entry; mark good after health checks, retain previous bootable version. User data needs independent backup. Secure Boot requires a verified chain and key lifecycle; the development probe is unsigned.

User themes are bounded declarative data, never executable plugins. Local search stays local; indexing is opt-in per location; clipboard history and telemetry default off. Login/lock must use secure compositor locking plus PAM, fail closed on locker death, and cover newly attached outputs. No lock overlay substitutes for that protocol.
