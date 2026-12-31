# Working on nova-linux

Read `PROJECT_STATUS.md`, `TODO.md`, and the earliest open gate in `ROADMAP.md` before changing code. Keep this project separate from Astra-Linux/Novaline Desktop. Add crates only for working components. Never modify the host session, bootloader, repositories or partitions to test changes. Use nested clients or disposable guests.

First-party code is MIT. Preserve third-party notices. Prefer safe Rust, document FFI invariants, and keep the compositor event loop nonblocking. Layouts supply icon geometry only; one engine owns all window motion. Do not implement Genie. Do not expose controls for unavailable backends.

Run `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace` and relevant integration scripts. Build ISO changes and boot them on OVMF before claiming boot success. Document what ran, what failed, changed paths, limitations and the next engineering gate in the status and changelog.

Native backend changes also require all-feature Clippy/tests and `scripts/test-drm-vm` in a guest. Do not edit a long-running shell driver in place while it is waiting for its VM: execute an immutable copy or wait for completion first. Use `PROJECT_STATUS.md`'s latest evidence section; earlier sections retain failed experiments and are not release claims.

Export actual VM scanout screenshots of visible milestones to `~/os-demos`. Both desktop and native-output test commands support `--screenshots "$HOME/os-demos"`. Keep earlier milestone captures.
