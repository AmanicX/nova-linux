# ADR 1 — Arch bootstrap and dependency boundaries

**Accepted for development only.** Arch's packaged archiso, kernel, Mesa and current Wayland stack are available together on the developer machine. Debian stable/live-build is a viable slower-moving alternative. Use Arch for its locally testable image tooling, not as an ABI for Nova packages. Keep distribution-specific input in `distro/` and the profile generator; do not link the compositor to libalpm. For releases, use dated repository snapshots, package signatures, manifests and a clean builder. Today's rolling profile does not reproduce an identical ISO indefinitely.

The first image tests precisely the EFI → GRUB → kernel → initramfs path, offline, without root. Its Rust PID 1 is a diagnostic only. The general-purpose live environment uses archiso and systemd, with no custom init. Only build that profile with privileges inside a disposable guest.

| Choice | Decision and validation gate |
|---|---|
| Smithay 0.7.0 | MIT; tested ABI is the pinned crate and lockfile. Use only nested Winit, GLES and Wayland frontend now. Upstream 0.7.1 exists; review changelog, advisories and nested test before updating. No libseat/DRM permission needed for this proof. |
| WGPU / Vulkan | Defer. Smithay's GLES buffer import and composition avoid crossing two rendering stacks for the first client. Reassess based on dmabuf, synchronization, HDR and timing measurements. |
| calloop / Tokio | calloop handles compositor file descriptors. Evaluate Tokio in I/O-heavy services; no async runtime in the render path by default. |
| zbus / Serde / SQLite | Candidates for authenticated D-Bus, versioned typed configs and transactional local catalogs respectively. No wire protocol or schemas committed yet. |
| Clap / tracing / rustls | CLI parsing, structured diagnostics and transport TLS candidates. TLS does not replace signed repository metadata. Prefer provider-maintained trust checks. |
| Iced / Slint | Prototype one Settings control with read-back, keyboard traversal, AT-SPI, RTL, fractional scale, IME and live theme changes. Iced's MIT license is attractive; review Slint's selected licensing path for OS distribution. Do not commit to either without measured text, accessibility and resource results. |

Record dependency version, source, maintenance/advisory status, chosen SPDX alternative, link/distribution terms and build target before adding each production dependency. Review lockfile diffs. First-party code is MIT; Smithay notice is preserved. Kernel, GRUB, firmware and Arch packages retain their own licenses: release engineering must assemble corresponding sources/offers where required, firmware redistribution permissions, notices and an SBOM before publishing images. No proprietary artwork or proprietary runners are included.
