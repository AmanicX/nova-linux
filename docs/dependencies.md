# Dependency record

The workspace lock pins exact Rust versions. These selected native Linux dependencies were checked through their installed Cargo metadata while bringing up the native backend:

| Crate | Version | Declared license | Declared minimum Rust |
|---|---|---|---|
| Smithay | 0.7.0 | MIT | 1.80.1 |
| drm | 0.14.1 | MIT | 1.66 |
| gbm | 0.18.0 | MIT | Not declared |
| input | 0.9.1 | MIT | 1.63 |
| libseat | 0.2.4 | MIT | Not declared |
| pixman | 0.2.1 | MIT | 1.65 |
| png | 0.17.16 | MIT OR Apache-2.0 | 1.57 |
| udev | 0.9.3 | MIT | Not declared |
| wayland-server | 0.31.14 | MIT | 1.71 |
| winit | 0.30.13 | Apache-2.0 | 1.70 |

These are **crate** licenses, not blanket licenses for the linked Linux libraries, firmware, GRUB, fonts, terminal or complete image. Preserve dynamic library/source obligations and every installed package's notices. First-party compositor code adapting Smithay's minimal example retains its upstream MIT notice in `licenses/Smithay-MIT.txt`; the integrated image carries the nova-linux MIT license.

Smithay default features remain disabled. Nested builds enable Winit, GLES, Wayland frontend and desktop primitives. `drm` additionally enables Smithay's DRM, GBM, udev, libinput, libseat and Pixman paths. The native GPU backend renders into GBM buffers through EGL/GLES. It does not use Vulkan or expose client DMA-BUF import.

The compositor event loop uses Smithay's calloop 0.14.5. Winit's client-side integration brings calloop 0.13.0 independently. Do not force an incompatible transitive upgrade solely to eliminate a duplicate: the two event-loop versions serve separate library APIs.

`build/rust-dependencies.json` is the local Cargo metadata inventory for all enabled features on x86_64 Linux. A generated inventory is not a license audit or a security certification. Cargo-audit 0.23.0 ran against RustSec database commit `f1343577cdf97ec26f4e60f70c91bba101db48f5` and scanned the 230 locked dependencies. It reported three warnings: unmaintained `cgmath` (`RUSTSEC-2026-0196`) and `paste` (`RUSTSEC-2024-0436`), plus `cgmath` soundness advisory `RUSTSEC-2026-0197`. The lock reaches these crates via Smithay and Smithay → Pixman respectively. No fixed release was listed; there is no `swap_columns` call in Nova or the pinned Smithay source. Keep the warnings visible and recheck upstream replacement/support before release. Complete the full license, image source distribution and SBOM review from the exact release build.
