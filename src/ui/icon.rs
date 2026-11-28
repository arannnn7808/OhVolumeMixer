use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

use super::canvas::{coverage, Bitmap, RectF, Rgb};

const BARS: [(f32, f32); 3] = [(0.25, 0.62), (0.5, 0.40), (0.75, 0.16)];

fn capsule(px: f32, py: f32, x: f32, top: f32, bottom: f32, half: f32) -> f32 {
    let rect = RectF {
        left: x - half,
        top,
        right: x + half,
        bottom,
    };
    coverage(px, py, rect, half)
}

pub fn bars_coverage(px: f32, py: f32, origin: (f32, f32), size: f32) -> f32 {
    let half = size * 0.09;
    let (lx, ly) = (px - origin.0, py - origin.1);
    BARS.iter()
        .map(|&(cx, top)| capsule(lx, ly, cx * size, top * size, size * 0.86, half))
        .fold(0.0f32, f32::max)
}

fn straight_pixels(size: i32, tile: Option<Rgb>) -> Vec<u32> {
    let sf = size as f32;
    let tile_rect = RectF::new(0.0, 0.0, sf, sf);
    let (glyph_origin, glyph_size) = match tile {
        Some(_) => ((sf * 0.18, sf * 0.16), sf * 0.64),
        None => ((0.0, 0.0), sf),
    };
    let mut pixels = vec![0u32; (size * size) as usize];
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let glyph = bars_coverage(fx, fy, glyph_origin, glyph_size);
            pixels[(y * size + x) as usize] = match tile {
                Some(rgb) => {
                    let a = coverage(fx, fy, tile_rect, sf * 0.22);
                    let [r, g, b] =
                        rgb.map(|v| (v + (255.0 - v) * glyph).round().clamp(0.0, 255.0) as u32);
                    (((a * 255.0).round() as u32) << 24) | (r << 16) | (g << 8) | b
                }
                None => (((glyph * 255.0).round() as u32) << 24) | 0x00FF_FFFF,
            };
        }
    }
    pixels
}

pub fn bitmap(size: i32, tile: Option<Rgb>) -> Bitmap {
    let pixels = straight_pixels(size, tile)
        .into_iter()
        .map(|p| {
            let a = (p >> 24) & 0xFF;
            let scale = |c: u32| (c * a + 127) / 255;
            (a << 24)
                | (scale((p >> 16) & 0xFF) << 16)
                | (scale((p >> 8) & 0xFF) << 8)
                | scale(p & 0xFF)
        })
        .collect();
    Bitmap { size, pixels }
}

pub fn build(size: i32, tile: Option<Rgb>) -> HICON {
    let source = straight_pixels(size, tile);
    unsafe {
        let header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(color) = CreateDIBSection(None, &header, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return HICON::default();
        };
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        pixels.copy_from_slice(&source);
        let mask = CreateBitmap(size, size, 1, 1, None);
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info).unwrap_or_default();
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}
