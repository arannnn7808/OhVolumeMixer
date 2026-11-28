use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{SetBkMode, DRAW_TEXT_FORMAT, HFONT, TRANSPARENT};

use super::canvas::{
    circle, coverage, draw_block, draw_text, mix, pack, rounded_distance, smoothstep, text_width,
    unpack, wrapped_height, Bitmap, RectF, Rgb, Surface,
};

pub struct Painter<'a> {
    pub surface: &'a mut Surface,
}

fn to_rect(r: RectF) -> RECT {
    RECT {
        left: r.left.round() as i32,
        top: r.top.round() as i32,
        right: r.right.round() as i32,
        bottom: r.bottom.round() as i32,
    }
}

impl<'a> Painter<'a> {
    pub fn new(surface: &'a mut Surface) -> Self {
        unsafe {
            SetBkMode(surface.dc, TRANSPARENT);
        }
        Self { surface }
    }

    pub fn fill(&mut self, color: Rgb) {
        let value = pack(color);
        self.surface.pixels().fill(value);
    }

    fn shape(&mut self, bounds: RectF, color: Rgb, opacity: f32, f: impl Fn(f32, f32) -> f32) {
        if opacity <= 0.0 {
            return;
        }
        let (w, h) = (self.surface.width, self.surface.height);
        let x0 = (bounds.left.floor() as i32).max(0);
        let y0 = (bounds.top.floor() as i32).max(0);
        let x1 = (bounds.right.ceil() as i32).min(w);
        let y1 = (bounds.bottom.ceil() as i32).min(h);
        let pixels = self.surface.pixels();
        for y in y0..y1 {
            for x in x0..x1 {
                let amount = f(x as f32 + 0.5, y as f32 + 0.5) * opacity;
                if amount > 0.0 {
                    let index = (y * w + x) as usize;
                    pixels[index] = pack(mix(unpack(pixels[index]), color, amount.min(1.0)));
                }
            }
        }
    }

    pub fn rect(&mut self, r: RectF, radius: f32, color: Rgb, opacity: f32) {
        self.shape(r.inset(-1.0), color, opacity, |x, y| {
            coverage(x, y, r, radius)
        });
    }

    pub fn stroke(&mut self, r: RectF, radius: f32, width: f32, color: Rgb, opacity: f32) {
        let inner = r.inset(width);
        let inner_radius = (radius - width).max(0.0);
        self.shape(r.inset(-1.0), color, opacity, |x, y| {
            coverage(x, y, r, radius) - coverage(x, y, inner, inner_radius)
        });
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: Rgb, opacity: f32) {
        let bounds = RectF::new(
            cx - radius - 1.0,
            cy - radius - 1.0,
            radius * 2.0 + 2.0,
            radius * 2.0 + 2.0,
        );
        self.shape(bounds, color, opacity, |x, y| circle(x, y, cx, cy, radius));
    }

    pub fn shadow(&mut self, r: RectF, radius: f32, blur: f32, offset: f32, opacity: f32) {
        let bounds = RectF {
            left: r.left - blur,
            top: r.top - blur + offset,
            right: r.right + blur,
            bottom: r.bottom + blur + offset,
        };
        self.shape(bounds, [0.0, 0.0, 0.0], opacity, |x, y| {
            let d = rounded_distance(x, y - offset, r, radius);
            (1.0 - smoothstep(-blur * 0.3, blur, d)).powi(2)
        });
    }

    pub fn text(&mut self, text: &str, r: RectF, font: HFONT, color: Rgb, align: DRAW_TEXT_FORMAT) {
        draw_text(self.surface.dc, text, to_rect(r), font, color, align);
    }

    pub fn block(&mut self, text: &str, r: RectF, font: HFONT, color: Rgb) {
        draw_block(self.surface.dc, text, to_rect(r), font, color);
    }

    pub fn block_height(&self, text: &str, font: HFONT, width: f32) -> f32 {
        wrapped_height(self.surface.dc, text, font, width.floor() as i32) as f32
    }

    pub fn text_width(&self, text: &str, font: HFONT) -> f32 {
        text_width(self.surface.dc, text, font) as f32
    }

    pub fn fade(&mut self, r: RectF, color: Rgb, amount: f32) {
        if amount <= 0.0 {
            return;
        }
        self.shape(r, color, amount, |_, _| 1.0);
    }

    pub fn bitmap(&mut self, bitmap: &Bitmap, x: f32, y: f32) {
        self.blit(
            &bitmap.pixels,
            bitmap.size,
            bitmap.size,
            x.round() as i32,
            y.round() as i32,
        );
    }

    pub fn surface(&mut self, source: &mut Surface, x: i32, y: i32) {
        let (w, h) = (source.width, source.height);
        let pixels = source.pixels().to_vec();
        self.blit(&pixels, w, h, x, y);
    }

    fn blit(&mut self, source: &[u32], sw: i32, sh: i32, x: i32, y: i32) {
        let (w, h) = (self.surface.width, self.surface.height);
        let pixels = self.surface.pixels();
        for sy in 0..sh {
            let ty = y + sy;
            if ty < 0 || ty >= h {
                continue;
            }
            for sx in 0..sw {
                let tx = x + sx;
                if tx < 0 || tx >= w {
                    continue;
                }
                let p = source[(sy * sw + sx) as usize];
                let a = ((p >> 24) & 0xFF) as f32 / 255.0;
                if a <= 0.0 {
                    continue;
                }
                let index = (ty * w + tx) as usize;
                let src = unpack(p);
                let dst = unpack(pixels[index]);
                pixels[index] = pack([
                    src[0] + dst[0] * (1.0 - a),
                    src[1] + dst[1] * (1.0 - a),
                    src[2] + dst[2] * (1.0 - a),
                ]);
            }
        }
    }
}
