use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    input::pointer::{CursorIcon, CursorImageStatus},
    utils::{Logical, Point, Transform},
};
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};
use xcursor::{parser::parse_xcursor, CursorTheme};

const MAX_CURSOR_FILE: u64 = 1024 * 1024;
const MAX_FRAME_EDGE: u32 = 128;

pub struct CursorFrame {
    pub buffer: MemoryRenderBuffer,
    pub hotspot: Point<i32, Logical>,
    delay: u64,
}

pub struct NamedCursors {
    theme: Option<CursorTheme>,
    entries: HashMap<CursorIcon, Vec<CursorFrame>>,
    current: Option<CursorIcon>,
    since: Instant,
    pub deadline: Option<Instant>,
    size: u32,
}

impl NamedCursors {
    pub fn new() -> Self {
        let name = std::env::var("XCURSOR_THEME").ok().filter(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        });
        let size = std::env::var("XCURSOR_SIZE")
            .ok()
            .and_then(|value| value.parse().ok())
            .filter(|size| (16..=MAX_FRAME_EDGE).contains(size))
            .unwrap_or(32);
        let theme = name.map(|name| CursorTheme::load(&name));
        Self {
            theme,
            entries: HashMap::new(),
            current: None,
            since: Instant::now(),
            deadline: None,
            size,
        }
    }

    pub fn frame(
        &mut self,
        status: &CursorImageStatus,
        reduced_motion: bool,
    ) -> Option<&CursorFrame> {
        self.deadline = None;
        let CursorImageStatus::Named(icon) = *status else {
            self.current = None;
            return None;
        };
        let now = Instant::now();
        if self.current != Some(icon) {
            self.current = Some(icon);
            self.since = now;
        }
        let theme = self.theme.as_ref()?;
        let size = self.size;
        let frames = self.entries.entry(icon).or_insert_with(|| {
            let frames = std::iter::once(icon.name())
                .chain(icon.alt_names().iter().copied())
                .filter_map(|name| theme.load_icon(name))
                .find_map(|path| load_frames(&path, size))
                .unwrap_or_default();
            if !frames.is_empty() && std::env::var_os("NOVA_SESSION_EVENTS").is_some() {
                eprintln!("nova-themed-cursor {}", icon.name());
            }
            frames
        });
        if frames.len() <= 1 || reduced_motion {
            return frames.first();
        }
        let total: u64 = frames.iter().map(|frame| frame.delay).sum();
        let mut elapsed = (now.duration_since(self.since).as_millis() % u128::from(total)) as u64;
        for frame in frames {
            if elapsed < frame.delay {
                self.deadline = Some(now + Duration::from_millis(frame.delay - elapsed));
                return Some(frame);
            }
            elapsed -= frame.delay;
        }
        None
    }
}

fn load_frames(path: &Path, size: u32) -> Option<Vec<CursorFrame>> {
    let mut bytes = Vec::new();
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    file.take(MAX_CURSOR_FILE + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_CURSOR_FILE || !bounded_frames(&bytes) {
        return None;
    }
    let images = parse_xcursor(&bytes)?;
    let nominal = images
        .iter()
        .map(|image| image.size)
        .min_by_key(|candidate| candidate.abs_diff(size))?;
    Some(
        images
            .into_iter()
            .filter(|image| image.size == nominal)
            .map(|image| {
                // Xcursor stores premultiplied ARGB words little-endian; DRM expects native endian.
                let pixels = image.pixels_rgba;
                #[cfg(target_endian = "big")]
                let pixels = {
                    let mut pixels = pixels;
                    for pixel in pixels.chunks_exact_mut(4) {
                        pixel.reverse();
                    }
                    pixels
                };
                let buffer = MemoryRenderBuffer::from_slice(
                    &pixels,
                    Fourcc::Argb8888,
                    (image.width as i32, image.height as i32),
                    1,
                    Transform::Normal,
                    None,
                );
                CursorFrame {
                    buffer,
                    hotspot: (image.xhot as i32, image.yhot as i32).into(),
                    delay: u64::from(image.delay.clamp(16, 10_000)),
                }
            })
            .collect(),
    )
}

impl smithay::wayland::tablet_manager::TabletSeatHandler for crate::protocol::App {}
smithay::delegate_cursor_shape!(crate::protocol::App);

// Bound allocation independently of the parser, including duplicate frame references.
fn bounded_frames(bytes: &[u8]) -> bool {
    fn word(bytes: &[u8], at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(
            bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
        ))
    }
    let Some(header) = word(bytes, 4).filter(|header| *header as usize <= bytes.len()) else {
        return false;
    };
    let Some(count) = word(bytes, 12).filter(|count| *count <= 128) else {
        return false;
    };
    let mut decoded = 0u64;
    for i in 0..count as usize {
        let entry = header as usize + 12 * i;
        if word(bytes, entry) != Some(0xfffd_0002) {
            continue;
        }
        let Some(pos) = word(bytes, entry + 8)
            .map(|value| value as usize)
            .filter(|pos| *pos <= bytes.len())
        else {
            return false;
        };
        let (Some(w), Some(h), Some(x), Some(y)) = (
            word(bytes, pos + 16),
            word(bytes, pos + 20),
            word(bytes, pos + 24),
            word(bytes, pos + 28),
        ) else {
            return false;
        };
        if w > MAX_FRAME_EDGE || h > MAX_FRAME_EDGE || x >= w || y >= h {
            return false;
        }
        decoded += u64::from(w) * u64::from(h) * 4;
    }
    decoded > 0 && decoded <= 2 * MAX_CURSOR_FILE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_cursor_payloads_with_invalid_dimensions_or_hotspots() {
        let mut bytes = b"Xcur".to_vec();
        for word in [
            16_u32,
            0x10000,
            1,
            0xfffd_0002,
            32,
            28,
            36,
            0xfffd_0002,
            32,
            1,
            32,
            32,
            4,
            4,
            30,
        ] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.resize(64 + 32 * 32 * 4, 0);
        assert!(bounded_frames(&bytes));
        let images = parse_xcursor(&bytes).unwrap();
        assert_eq!(
            (images[0].xhot, images[0].yhot, images[0].delay),
            (4, 4, 30)
        );
        bytes[52..56].copy_from_slice(&32_u32.to_le_bytes());
        assert!(!bounded_frames(&bytes));
        bytes[52..56].copy_from_slice(&4_u32.to_le_bytes());
        bytes[44..48].copy_from_slice(&4096_u32.to_le_bytes());
        assert!(!bounded_frames(&bytes));
    }
}
