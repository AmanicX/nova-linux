# Native design contract (proposed)

The desktop is a working surface: the active document receives the strongest contrast. Keep workspace navigation stable while clients come and go. Native Nova's workspace rail shows the current workspace and its windows together; users can navigate it by keyboard without opening an overview.

| Semantic token | Charcoal | Cream |
|---|---|---|
| background / base | `#202326` / `#2A2E32` | `#F3EDDF` / `#F8F3E8` |
| elevated | `#33383D` | `#FFF9EF` |
| primary / secondary text | `#F2F3EF` / `#BFC5CA` | `#242727` / `#505751` |
| accent / focus ring | `#A1CFBF` | `#28634F` |
| border | `#50585F` | `#CBC3B6` |

Use 4 logical pixels as the spacing unit, 8 for controls, 12 for panels' corner radius. Body text defaults to 15 logical pixels with system sans fallbacks. Never bake labels into textures. Frosted surfaces start with high tint coverage; test contrast after compositing over both black and white. Liquid refraction is an opt-in renderer capability. Opaque mode removes sampling and distortion while retaining geometry, focus outlines and text colors. Never rely on tint alone to communicate disabled, selected or destructive state.

Theme format direction: versioned TOML with metadata, one bounded parent reference, light/dark token tables, material values and asset references confined to the import directory. Reject cycles, path traversal, oversize assets and unsupported major versions before an atomic install. System reduced-motion and contrast preferences override theme suggestions. Provide explicit fallback tokens for third-party clients through settings portals and toolkit adapters.

Before approving UI: check keyboard-only operation, AT-SPI names and roles, 200% text scaling, RTL navigation, 4.5:1 body-text contrast, 3:1 non-text contrast and reduced motion. Capture each layout in dark/cream and frosted/solid at integer and fractional scale. These are design targets; the nested test window does not implement this theme system.
