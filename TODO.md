# Next engineering gates, in order

1. Connect the working minimize/restore transitions to shell icon destinations, followed by close transitions. The current VM-tested fallback targets the bottom edge.
2. Test VT handoff, client death during a live grab, foreign-client move serials, output resizing and device removal. Native input, rendered resize pixels, stale move serial rejection, abrupt disconnect recovery, null-buffer unmap/remap and focus-loss cleanup already have passing checks.
3. Bring up a native accelerated output path and material rendering. Retain the software fallback demonstrated in the VM tests.
4. Build the shell, Settings and installer. Hold multi-OS compatibility until there is a verified install. Keep Store, File Manager and additional native apps for the final application milestone.
