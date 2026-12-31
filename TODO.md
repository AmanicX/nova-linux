# Next engineering gates, in order

1. Implement and test live native display mode changes, and verify move serials cannot be used by a different client. VT handoff and USB mouse/keyboard removal passed in the DRM guest. Client death during a live grab and shelf relocation after a nested output resize passed in private X.
2. Bring up a native accelerated output path and material rendering. Retain the software fallback demonstrated in the VM tests.
3. Build the shell, Settings and installer. Hold multi-OS compatibility until there is a verified install. Keep Store, File Manager and additional native apps for the final application milestone.
