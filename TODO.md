# Next engineering gates, in order

1. Verify move serials cannot be used by a different client. Live native display mode changes, VT handoff and USB mouse/keyboard removal have DRM VM coverage. Client death during a live grab and shelf relocation after a nested output resize passed in private X.
2. Bring up a native accelerated output path and material rendering. Retain the software fallback demonstrated in the VM tests.
3. Build the shell, Settings and installer. Hold multi-OS compatibility until there is a verified install. Keep Store, File Manager and additional native apps for the final application milestone.
