//! Small Wayland helpers shared by the capture, overlay and editor clients.

use smithay_client_toolkit::dispatch2::Dispatch2;
use wayland_client::{Connection, Proxy, QueueHandle};

/// User data for objects whose events we never need (managers, factories).
pub struct Ignore;

impl<I: Proxy, S> Dispatch2<I, S> for Ignore {
    fn event(&self, _: &mut S, _: &I, _: I::Event, _: &Connection, _: &QueueHandle<S>) {}
}

/// How to read one shm format (a DRM fourcc: pixels are little-endian words).
#[derive(Clone, Copy)]
struct Layout {
    bpp: usize,
    /// Bit offsets of red, green and blue within the word.
    shifts: (u32, u32, u32),
    /// 10-bit channels are cut to 8 bits: screenshots are 8-bit PNGs anyway.
    bits: u32,
}

/// The formats we read. wlroots offers 24-bit ones on some outputs (e.g.
/// nested sessions); anything else is `None`.
fn layout(format: wayland_client::protocol::wl_shm::Format) -> Option<Layout> {
    use wayland_client::protocol::wl_shm::Format as F;
    let (bpp, shifts, bits) = match format {
        F::Xrgb8888 | F::Argb8888 => (4, (16, 8, 0), 8),
        F::Xbgr8888 | F::Abgr8888 => (4, (0, 8, 16), 8),
        F::Xrgb2101010 | F::Argb2101010 => (4, (20, 10, 0), 10),
        F::Xbgr2101010 | F::Abgr2101010 => (4, (0, 10, 20), 10),
        F::Rgb888 => (3, (16, 8, 0), 8),
        F::Bgr888 => (3, (0, 8, 16), 8),
        _ => return None,
    };
    Some(Layout { bpp, shifts, bits })
}

pub fn bytes_per_pixel(format: wayland_client::protocol::wl_shm::Format) -> Option<u32> {
    layout(format).map(|l| l.bpp as u32)
}

pub fn readable_format(format: wayland_client::protocol::wl_shm::Format) -> bool {
    layout(format).is_some()
}

/// Turn an shm buffer into opaque RGBA bytes, or `None` for a format we do
/// not read.
pub fn to_rgba(format: wayland_client::protocol::wl_shm::Format, src: &[u8], w: u32, h: u32, stride: u32) -> Option<Vec<u8>> {
    let Layout { bpp, shifts: (rs, gs, bs), bits } = layout(format)?;
    let drop = bits - 8;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in src.chunks(stride as usize).take(h as usize) {
        for p in row[..w as usize * bpp].chunks_exact(bpp) {
            let v = u32::from_le_bytes([p[0], p[1], p[2], if bpp == 4 { p[3] } else { 0 }]);
            out.extend_from_slice(&[(v >> (rs + drop)) as u8, (v >> (gs + drop)) as u8, (v >> (bs + drop)) as u8, 255]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wayland_client::protocol::wl_shm::Format as F;

    #[test]
    fn reads_32_and_24_bit_pixels() {
        // Red in each format's little-endian byte order.
        assert_eq!(to_rgba(F::Xrgb8888, &[0, 0, 255, 0], 1, 1, 4), Some(vec![255, 0, 0, 255]));
        assert_eq!(to_rgba(F::Xbgr8888, &[255, 0, 0, 0], 1, 1, 4), Some(vec![255, 0, 0, 255]));
        assert_eq!(to_rgba(F::Bgr888, &[255, 0, 0], 1, 1, 3), Some(vec![255, 0, 0, 255]));
        assert_eq!(to_rgba(F::Rgb888, &[0, 0, 255], 1, 1, 3), Some(vec![255, 0, 0, 255]));
        // Rows are padded to the stride.
        assert_eq!(to_rgba(F::Bgr888, &[0, 255, 0, 9, 0, 0, 255, 9], 1, 2, 4), Some(vec![0, 255, 0, 255, 0, 0, 255, 255]));
        assert_eq!(to_rgba(F::C8, &[0], 1, 1, 1), None);
    }
}
