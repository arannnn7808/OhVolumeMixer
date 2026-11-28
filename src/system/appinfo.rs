use std::sync::Arc;

use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY,
    SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};

const ICON_SOURCE_SIZE: i32 = 96;

pub struct IconImage {
    pub size: i32,
    pub pixels: Vec<u32>,
}

#[derive(Clone, Default)]
pub struct AppVisual {
    pub name: Option<String>,
    pub icon: Option<Arc<IconImage>>,
}

pub fn lookup(app_id: Option<&str>, exe: Option<&str>) -> AppVisual {
    let packaged = app_id
        .map(|id| format!("shell:AppsFolder\\{id}"))
        .and_then(|path| shell_item(&path));
    let file = exe.and_then(shell_item);

    let name = packaged.as_ref().and_then(item_name);
    let icon = packaged
        .as_ref()
        .and_then(item_icon)
        .or_else(|| file.as_ref().and_then(item_icon))
        .map(Arc::new);
    AppVisual { name, icon }
}

fn shell_item(path: &str) -> Option<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None).ok() }
}

fn item_name(item: &IShellItem) -> Option<String> {
    unsafe {
        let raw = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let text = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        text.filter(|t| !t.is_empty())
    }
}

fn item_icon(item: &IShellItem) -> Option<IconImage> {
    unsafe {
        let factory: IShellItemImageFactory = item.cast().ok()?;
        let size = SIZE {
            cx: ICON_SOURCE_SIZE,
            cy: ICON_SOURCE_SIZE,
        };
        let bitmap = factory
            .GetImage(size, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
            .ok()?;
        let image = bitmap_pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        image
    }
}

fn bitmap_pixels(bitmap: HBITMAP) -> Option<IconImage> {
    unsafe {
        let mut info = BITMAP::default();
        let read = GetObjectW(
            bitmap.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut info as *mut _ as *mut _),
        );
        if read == 0 || info.bmWidth <= 0 || info.bmHeight == 0 {
            return None;
        }
        let width = info.bmWidth;
        let height = info.bmHeight.abs();
        let mut header = BITMAPINFO {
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
        let mut raw = vec![0u32; (width * height) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(raw.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }

        let size = width.min(height);
        let mut pixels = Vec::with_capacity((size * size) as usize);
        for y in 0..size {
            let row = (y * width) as usize;
            pixels.extend_from_slice(&raw[row..row + size as usize]);
        }
        normalize_alpha(&mut pixels);
        Some(IconImage { size, pixels })
    }
}

fn normalize_alpha(pixels: &mut [u32]) {
    let channels = |p: u32| {
        (
            (p >> 24) & 0xFF,
            (p >> 16) & 0xFF,
            (p >> 8) & 0xFF,
            p & 0xFF,
        )
    };
    if pixels.iter().all(|&p| p >> 24 == 0) {
        pixels.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        return;
    }
    let straight = pixels.iter().any(|&p| {
        let (a, r, g, b) = channels(p);
        r > a || g > a || b > a
    });
    if straight {
        for p in pixels.iter_mut() {
            let (a, r, g, b) = channels(*p);
            let scale = |c: u32| (c * a + 127) / 255;
            *p = (a << 24) | (scale(r) << 16) | (scale(g) << 8) | scale(b);
        }
    }
}
