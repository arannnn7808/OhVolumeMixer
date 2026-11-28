use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};

pub type Rgb = [f32; 3];

pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u32,
    pub width: i32,
    pub height: i32,
}

impl Surface {
    pub fn new(width: i32, height: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) =
                CreateDIBSection(Some(dc), &header, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(dc);
                return None;
            };
            let previous = SelectObject(dc, bitmap.into());
            Some(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                width,
                height,
            })
        }
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height) as usize) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[derive(Clone, Copy)]
pub struct RectF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl RectF {
    pub fn new(left: f32, top: f32, width: f32, height: f32) -> Self {
        Self {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    pub fn width(self) -> f32 {
        self.right - self.left
    }

    pub fn height(self) -> f32 {
        self.bottom - self.top
    }

    pub fn inset(self, amount: f32) -> Self {
        Self {
            left: self.left + amount,
            top: self.top + amount,
            right: self.right - amount,
            bottom: self.bottom - amount,
        }
    }

    pub fn contains(self, x: f32, y: f32, pad: f32) -> bool {
        x >= self.left - pad
            && x <= self.right + pad
            && y >= self.top - pad
            && y <= self.bottom + pad
    }
}

pub fn rounded_distance(x: f32, y: f32, rect: RectF, radius: f32) -> f32 {
    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    let hx = (rect.right - rect.left) * 0.5 - radius;
    let hy = (rect.bottom - rect.top) * 0.5 - radius;
    let qx = (x - cx).abs() - hx;
    let qy = (y - cy).abs() - hy;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - radius
}

pub fn coverage(x: f32, y: f32, rect: RectF, radius: f32) -> f32 {
    (0.5 - rounded_distance(x, y, rect, radius)).clamp(0.0, 1.0)
}

pub fn circle(x: f32, y: f32, cx: f32, cy: f32, radius: f32) -> f32 {
    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - radius;
    (0.5 - d).clamp(0.0, 1.0)
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn mix(base: Rgb, top: Rgb, amount: f32) -> Rgb {
    [
        base[0] + (top[0] - base[0]) * amount,
        base[1] + (top[1] - base[1]) * amount,
        base[2] + (top[2] - base[2]) * amount,
    ]
}

pub fn pack(rgb: Rgb) -> u32 {
    let [r, g, b] = rgb.map(|c| c.round().clamp(0.0, 255.0) as u32);
    (r << 16) | (g << 8) | b
}

pub fn unpack(pixel: u32) -> Rgb {
    [
        ((pixel >> 16) & 0xFF) as f32,
        ((pixel >> 8) & 0xFF) as f32,
        (pixel & 0xFF) as f32,
    ]
}

pub fn colorref(rgb: Rgb) -> windows::Win32::Foundation::COLORREF {
    let [r, g, b] = rgb.map(|c| c.round().clamp(0.0, 255.0) as u32);
    windows::Win32::Foundation::COLORREF(r | (g << 8) | (b << 16))
}

pub struct Bitmap {
    pub size: i32,
    pub pixels: Vec<u32>,
}

pub fn resample(source_size: i32, source: &[u32], size: i32) -> Bitmap {
    let ratio = source_size as f32 / size as f32;
    let mut pixels = vec![0u32; (size * size) as usize];
    for dy in 0..size {
        let y0 = dy as f32 * ratio;
        let y1 = y0 + ratio;
        for dx in 0..size {
            let x0 = dx as f32 * ratio;
            let x1 = x0 + ratio;
            let mut acc = [0.0f32; 4];
            let mut total = 0.0;
            let mut sy = y0.floor() as i32;
            while (sy as f32) < y1 && sy < source_size {
                let wy = (y1.min(sy as f32 + 1.0) - y0.max(sy as f32)).max(0.0);
                let mut sx = x0.floor() as i32;
                while (sx as f32) < x1 && sx < source_size {
                    let wx = (x1.min(sx as f32 + 1.0) - x0.max(sx as f32)).max(0.0);
                    let w = wx * wy;
                    let p = source[(sy * source_size + sx) as usize];
                    acc[0] += ((p >> 24) & 0xFF) as f32 * w;
                    acc[1] += ((p >> 16) & 0xFF) as f32 * w;
                    acc[2] += ((p >> 8) & 0xFF) as f32 * w;
                    acc[3] += (p & 0xFF) as f32 * w;
                    total += w;
                    sx += 1;
                }
                sy += 1;
            }
            if total > 0.0 {
                let [a, r, g, b] = acc.map(|c| (c / total).round().clamp(0.0, 255.0) as u32);
                pixels[(dy * size + dx) as usize] = (a << 24) | (r << 16) | (g << 8) | b;
            }
        }
    }
    Bitmap { size, pixels }
}

mod text {
    use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
    use windows::Win32::Graphics::Gdi::{
        DrawTextW, GetTextExtentPoint32W, SelectObject, SetTextColor, DRAW_TEXT_FORMAT,
        DT_CALCRECT, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
        DT_WORDBREAK, HDC, HFONT,
    };

    pub fn width(dc: HDC, text: &str, font: HFONT) -> i32 {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            let previous = SelectObject(dc, font.into());
            let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
            SelectObject(dc, previous);
        }
        size.cx
    }

    pub fn wrapped_height(dc: HDC, text: &str, font: HFONT, width: i32) -> i32 {
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width.max(1),
            bottom: 0,
        };
        unsafe {
            let previous = SelectObject(dc, font.into());
            DrawTextW(
                dc,
                &mut wide,
                &mut rect,
                DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX | DT_LEFT,
            );
            SelectObject(dc, previous);
        }
        rect.bottom - rect.top
    }

    fn audit(dc: HDC, text: &str, rect: RECT, font: HFONT) {
        if cfg!(debug_assertions) && !text.trim().is_empty() {
            let needed = width(dc, text, font);
            let available = rect.right - rect.left;
            if needed > available + 1 {
                eprintln!("overflow {needed}>{available}: {text}");
            }
        }
    }

    fn draw(
        dc: HDC,
        text: &str,
        rect: RECT,
        font: HFONT,
        color: COLORREF,
        format: DRAW_TEXT_FORMAT,
    ) {
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rect = rect;
        unsafe {
            let previous = SelectObject(dc, font.into());
            SetTextColor(dc, color);
            DrawTextW(dc, &mut wide, &mut rect, format | DT_NOPREFIX);
            SelectObject(dc, previous);
        }
    }

    pub fn line(
        dc: HDC,
        text: &str,
        rect: RECT,
        font: HFONT,
        color: COLORREF,
        align: DRAW_TEXT_FORMAT,
    ) {
        audit(dc, text, rect, font);
        draw(
            dc,
            text,
            rect,
            font,
            color,
            align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
    }

    pub fn block(dc: HDC, text: &str, rect: RECT, font: HFONT, color: COLORREF) {
        let needed = wrapped_height(dc, text, font, rect.right - rect.left);
        if cfg!(debug_assertions) && needed > rect.bottom - rect.top + 1 {
            eprintln!("overflow block {needed}>{}: {text}", rect.bottom - rect.top);
        }
        draw(
            dc,
            text,
            rect,
            font,
            color,
            DT_WORDBREAK | DT_LEFT | DT_END_ELLIPSIS,
        );
    }
}

pub use text::{width as text_width, wrapped_height};

pub fn draw_text(
    dc: windows::Win32::Graphics::Gdi::HDC,
    text: &str,
    rect: windows::Win32::Foundation::RECT,
    font: windows::Win32::Graphics::Gdi::HFONT,
    color: Rgb,
    align: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT,
) {
    text::line(dc, text, rect, font, colorref(color), align);
}

pub fn draw_block(
    dc: windows::Win32::Graphics::Gdi::HDC,
    text: &str,
    rect: windows::Win32::Foundation::RECT,
    font: windows::Win32::Graphics::Gdi::HFONT,
    color: Rgb,
) {
    text::block(dc, text, rect, font, colorref(color));
}
