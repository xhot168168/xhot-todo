//! 用系统的 Core Animation 画山和 XHot，不动用本程序的 GPU。
//!
//! Apple 芯片上，进程只要让 GPU 干活，哪怕只清一张小图，驱动就给它固定占住一大块内存
//! （M3 Max 上约 200 MB），闲下来约一秒才还。山和 XHot 动得最久，又不牵动界面的其他部分，
//! 所以交给系统的窗口服务去合成：这里只摆放图层，摆多少个都不占这笔内存。

use std::collections::HashMap;

use gpui::{App, DevicePixels, Hsla, SharedString, SvgSize, TransformationMatrix, Window, size};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSView;
use objc2_core_foundation::{CFData, CFRetained, CGAffineTransform, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapInfo, CGColor, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage,
    CGImageAlphaInfo, CGImageByteOrderInfo, CGMutablePath,
};
use objc2_quartz_core::{CALayer, CAShapeLayer, CATransaction};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::sprite::{Canvas, Sprite};

/// 图比屏幕像素再细几倍，与 GPUI 画 SVG 时一致，转起来才同样清晰。
const FINE: f32 = 2.;
/// 折线的尖角最多伸出多长，与 GPUI 一致。
const MITER: f64 = 4.;

type Rgb = [u8; 3];

/// 一张已经上好色的图，和它的宽高，逻辑像素。
struct Picture {
    image: CFRetained<CGImage>,
    size: (f64, f64),
}

/// 图层此刻的样子，没变就不用再告诉系统。
#[derive(PartialEq)]
struct Shown {
    name: SharedString,
    color: Rgb,
    place: TransformationMatrix,
    opacity: f32,
    order: usize,
}

struct Slot<L, S> {
    layer: Retained<L>,
    /// `None` 表示藏着。
    shown: Option<S>,
}

pub struct Layers {
    root: Retained<CALayer>,
    sprites: Vec<Slot<CALayer, Shown>>,
    lines: Vec<Slot<CAShapeLayer, ()>>,
    pictures: HashMap<(SharedString, Rgb), Picture>,
    scale: f32,
}

impl Layers {
    /// 盖在 `window` 的内容上面，先藏着。
    pub fn attach(window: &Window) -> Option<Self> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return None;
        };
        // SAFETY: 句柄来自仍打开着的窗口，GPUI 只在主线程调用界面代码。
        let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
        let below = view.layer()?;
        let root = CALayer::new();
        // 与 GPUI 一样以左上角为原点，y 向下。
        root.setGeometryFlipped(!below.contentsAreFlipped());
        root.setMasksToBounds(true);
        root.setHidden(true);
        below.addSublayer(&root);
        Some(Self {
            root,
            sprites: Vec::new(),
            lines: Vec::new(),
            pictures: HashMap::new(),
            scale: 0.,
        })
    }

    /// 换成 `paint` 画的内容，并显示出来。
    pub fn show(&mut self, window: &Window, cx: &App, paint: impl FnOnce(&mut Canvas)) {
        let scale = window.scale_factor();
        if self.scale != scale {
            self.scale = scale;
            self.clear();
        }
        let view = window.viewport_size();
        without_animation(|| {
            self.root.setFrame(CGRect::new(
                CGPoint::ZERO,
                CGSize::new(view.width.into(), view.height.into()),
            ));
            let mut pen = Pen {
                layers: self,
                cx,
                sprites: 0,
                lines: 0,
            };
            paint(&mut Canvas::Layers(&mut pen));
            let (sprites, lines) = (pen.sprites, pen.lines);
            for slot in &mut self.sprites[sprites..] {
                if slot.shown.take().is_some() {
                    slot.layer.setHidden(true);
                }
            }
            for slot in &mut self.lines[lines..] {
                if slot.shown.take().is_some() {
                    slot.layer.setHidden(true);
                }
            }
            self.root.setHidden(false);
        });
    }

    /// 藏起来，并放掉所有图：下次显示时配色可能已经换了。
    pub fn hide(&mut self) {
        without_animation(|| {
            self.root.setHidden(true);
            self.clear();
        });
    }

    fn clear(&mut self) {
        for slot in self.sprites.drain(..) {
            slot.layer.removeFromSuperlayer();
        }
        self.pictures.clear();
    }

    fn picture(&mut self, art: &Sprite, color: Rgb, cx: &App) -> Option<&Picture> {
        let key = (art.name.clone(), color);
        if !self.pictures.contains_key(&key) {
            let picture = draw(art, color, self.scale * FINE, cx)?;
            self.pictures.insert(key.clone(), picture);
        }
        self.pictures.get(&key)
    }
}

impl Drop for Layers {
    fn drop(&mut self) {
        self.root.removeFromSuperlayer();
    }
}

/// 正在摆放的这一帧；先画的在下面。
pub struct Pen<'a> {
    layers: &'a mut Layers,
    cx: &'a App,
    sprites: usize,
    lines: usize,
}

impl Pen<'_> {
    pub fn sprite(&mut self, art: &Sprite, place: TransformationMatrix, color: Hsla) {
        let (color, opacity) = split(color);
        let shown = Shown {
            name: art.name.clone(),
            color,
            place,
            opacity,
            order: self.sprites + self.lines,
        };
        let index = self.sprites;
        self.sprites += 1;
        if let Some(slot) = self.layers.sprites.get(index)
            && slot.shown.as_ref() == Some(&shown)
        {
            return;
        }
        if index == self.layers.sprites.len() {
            let layer = CALayer::new();
            self.layers.root.addSublayer(&layer);
            self.layers.sprites.push(Slot { layer, shown: None });
        }
        let layer = self.layers.sprites[index].layer.clone();
        let before = self.layers.sprites[index].shown.take();
        let same = |old: &Shown| (&old.name, old.color) == (&shown.name, shown.color);
        if !before.as_ref().is_some_and(same) {
            let Some(picture) = self.layers.picture(art, color, self.cx) else {
                layer.setHidden(true);
                return;
            };
            let image: &CGImage = &picture.image;
            // SAFETY: `CGImage` 是图层内容允许的类型，也可以当作普通对象传递。
            unsafe { layer.setContents(Some(&*(&raw const *image).cast::<AnyObject>())) };
            let (width, height) = picture.size;
            layer.setBounds(CGRect::new(CGPoint::ZERO, CGSize::new(width, height)));
        }
        let [[a, c], [b, d]] = place.rotation_scale.map(|row| row.map(f64::from));
        let [x, y] = place.translation.map(f64::from);
        layer.setPosition(CGPoint::new(x, y));
        layer.setAffineTransform(CGAffineTransform {
            a,
            b,
            c,
            d,
            tx: 0.,
            ty: 0.,
        });
        layer.setOpacity(opacity);
        layer.setZPosition(shown.order as f64);
        layer.setHidden(false);
        self.layers.sprites[index].shown = Some(shown);
    }

    pub fn line(&mut self, points: &[(f32, f32)], width: f32, color: Hsla) {
        let index = self.lines;
        if index == self.layers.lines.len() {
            let layer = CAShapeLayer::new();
            layer.setFillColor(None);
            layer.setMiterLimit(MITER);
            self.layers.root.addSublayer(&layer);
            self.layers.lines.push(Slot { layer, shown: None });
        }
        let path = CGMutablePath::new();
        for (i, (x, y)) in points.iter().enumerate() {
            let (x, y) = (f64::from(*x), f64::from(*y));
            // SAFETY: 路径刚建好，变换矩阵允许为空。
            unsafe {
                if i == 0 {
                    CGMutablePath::move_to_point(Some(&path), std::ptr::null(), x, y);
                } else {
                    CGMutablePath::add_line_to_point(Some(&path), std::ptr::null(), x, y);
                }
            }
        }
        let (color, opacity) = split(color);
        let [r, g, b] = color.map(|value| f64::from(value) / 255.);
        let slot = &mut self.layers.lines[index];
        slot.layer.setPath(Some(&path));
        slot.layer
            .setStrokeColor(Some(&CGColor::new_srgb(r, g, b, 1.)));
        slot.layer.setLineWidth(width.into());
        slot.layer.setOpacity(opacity);
        slot.layer.setZPosition((self.sprites + self.lines) as f64);
        slot.layer.setHidden(false);
        slot.shown = Some(());
        self.lines += 1;
    }
}

/// 改图层默认会带过渡动画，这里要立即生效。
fn without_animation(change: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    change();
    CATransaction::commit();
}

fn split(color: Hsla) -> (Rgb, f32) {
    let color = color.to_rgb();
    let byte = |value: f32| (value * 255.).round() as u8;
    ([byte(color.r), byte(color.g), byte(color.b)], color.a)
}

/// 按 `scale` 画出 `art` 并上色，裁掉四周的空白，中心不变。
fn draw(art: &Sprite, color: Rgb, scale: f32, cx: &App) -> Option<Picture> {
    let pixels = DevicePixels((art.side * scale).ceil() as i32);
    let renderer = cx.svg_renderer();
    let whole = renderer
        .parse_svg(art.svg.as_bytes())
        .and_then(|svg| renderer.render_parsed(&svg, SvgSize::Size(size(pixels, pixels))));
    let whole = match whole {
        Ok(whole) => whole,
        Err(error) => {
            eprintln!("画 {} 失败：{error}", art.name);
            return None;
        }
    };
    let area = whole.size(0);
    let (width, height) = (area.width.0 as usize, area.height.0 as usize);
    let data = whole.as_bytes(0)?;
    let alpha = |x: usize, y: usize| data[(y * width + x) * 4 + 3];
    let (mut left, mut top) = (width / 2, height / 2);
    for y in 0..height {
        for x in 0..width {
            if alpha(x, y) > 0 {
                left = left.min(x).min(width - 1 - x);
                top = top.min(y).min(height - 1 - y);
            }
        }
    }
    // 边上留一圈透明，转起来边缘才平滑。
    let (left, top) = (left.saturating_sub(1), top.saturating_sub(1));
    let (w, h) = (width - left * 2, height - top * 2);
    let mut bytes = Vec::with_capacity(w * h * 4);
    for y in top..top + h {
        for x in left..left + w {
            let alpha = alpha(x, y);
            let shade = |value: u8| ((u16::from(value) * u16::from(alpha) + 127) / 255) as u8;
            bytes.extend([shade(color[0]), shade(color[1]), shade(color[2]), alpha]);
        }
    }
    let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(&bytes)))?;
    let space = CGColorSpace::new_device_rgb()?;
    let info =
        CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::OrderDefault.0);
    // SAFETY: 宽高、每行字节数与数据长度一致；解码表允许为空。
    let image = unsafe {
        CGImage::new(
            w,
            h,
            8,
            32,
            w * 4,
            Some(&space),
            info,
            Some(&provider),
            std::ptr::null(),
            true,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }?;
    // 边长取整到像素后与原来的差别，在这里补回来。
    let unit = f64::from(art.side) / width as f64;
    Some(Picture {
        image,
        size: (w as f64 * unit, h as f64 * unit),
    })
}
