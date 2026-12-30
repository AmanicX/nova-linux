# ADR 2 — Offline disposable image builder

**Accepted for bring-up.** Host root is not available or needed. An official Arch installation ISO verified against the supported release signer boots as a QEMU guest. Kernel/initrd are extracted from that same verified image for unattended builder startup. Only the new `NOVA_WORK` regular-file disk is writable; the Arch ISO and `NOVA_INPUT` dependency medium are read-only. No NIC, host filesystem export or forwarding is attached to the builder.

Resolve input packages against a copied pacman database with an empty installed set. Check exact name/version/file/SHA-256 tuples against `distro/live/inputs.lock`, and supply detached package signatures. Inside the guest, pacman validates those signatures using the keyring initialized from the trusted Arch release. Never use `TrustAll` or weaken `SigLevel`. Local repository databases are not signed snapshots: the committed package lock limits the accepted set but is not a replacement for independently verified release inputs.

`mkarchiso` runs only after checking the guest virtualization type and both mounted volume labels. The diagnostic root's inherited NTP wait is disabled only in the **offline builder**, whose clock comes from the VM RTC. The produced live image retains normal service security. Extract artifacts from the stopped guest filesystem using read-only debugfs commands. Keep serial logs and manifests alongside each image.

The first live image exposed an interactive `systemd-firstboot` timezone prompt. UTC, a console keymap and a live-only service condition address that missing configuration. Root stays locked; tty1 logs into `nova` without granting wheel membership or host filesystem access. The acceptance harness supplies its own ephemeral systemd service through QEMU SMBIOS credentials; it is not baked into the shipping image.

Exact package locks are not enough for bit-identical ISOs: archive order, image UUIDs, toolchain versions and build timestamps remain reproducibility work.
