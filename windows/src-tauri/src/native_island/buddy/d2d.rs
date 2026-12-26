// paint.rs's Painter over Direct2D (Windows): a DC render target bound to the
// layered window's 32-bit DIB, path geometries for every shape, solid and
// gradient brushes, geometric-mask layers for clips, DirectWrite for the tag's
// "!" and "?" and the sleeping "z". Made when his window is, dropped with it.

use std::mem::ManuallyDrop;

use windows::core::w;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
    D2D1_FILL_MODE_ALTERNATE, D2D1_FILL_MODE_WINDING, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Brush, ID2D1DCRenderTarget, ID2D1Factory, ID2D1Geometry, ID2D1PathGeometry, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_CUSTOM, D2D1_DASH_STYLE_SOLID, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_LINE_JOIN_ROUND, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Foundation::RECT;
use windows_numerics::{Matrix3x2, Vector2};

use super::paint::{Line, Mat, Paint, Painter, Path, Rgba, Seg};

pub struct D2d {
    factory: ID2D1Factory,
    rt: ID2D1DCRenderTarget,
    dw: IDWriteFactory,
    round: Option<ID2D1StrokeStyle>,
    /// The other stroke styles asked for (butt ends, dashes), made once each.
    styles: Vec<((Line, i32), Option<ID2D1StrokeStyle>)>,
}

fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 }
}

fn matrix(m: &Mat) -> Matrix3x2 {
    let [a, b, c, d, e, f] = m.0;
    Matrix3x2 { M11: a, M12: b, M21: c, M22: d, M31: e, M32: f }
}

impl D2d {
    pub fn new() -> Option<D2d> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let rt = factory.CreateDCRenderTarget(&props).ok()?;
            let dw = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED).ok()?;
            let round = factory
                .CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        dashCap: D2D1_CAP_STYLE_ROUND,
                        lineJoin: D2D1_LINE_JOIN_ROUND,
                        miterLimit: 10.0,
                        dashStyle: D2D1_DASH_STYLE_SOLID,
                        dashOffset: 0.0,
                    },
                    None,
                )
                .ok();
            Some(D2d { factory, rt, dw, round, styles: Vec::new() })
        }
    }

    /// Clears `dc`'s `w`×`h` pixels and draws `f` into them (premultiplied BGRA).
    pub fn frame(&mut self, dc: HDC, w: u32, h: u32, f: impl FnOnce(&mut D2d)) -> bool {
        unsafe {
            let full = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
            if self.rt.BindDC(dc, &full).is_err() {
                return false;
            }
            self.rt.BeginDraw();
            self.rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            f(self);
            self.rt.SetTransform(&matrix(&Mat::ID));
            self.rt.EndDraw(None, None).is_ok()
        }
    }

    fn geometry(&self, p: &Path) -> Option<ID2D1PathGeometry> {
        unsafe {
            let g = self.factory.CreatePathGeometry().ok()?;
            let sink = g.Open().ok()?;
            sink.SetFillMode(if p.evenodd { D2D1_FILL_MODE_ALTERNATE } else { D2D1_FILL_MODE_WINDING });
            let mut open = false;
            for s in &p.segs {
                match *s {
                    Seg::Move(x, y) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(v(x, y), D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                    }
                    Seg::Line(x, y) => sink.AddLine(v(x, y)),
                    Seg::Cubic(a, b, c, d, e, f) => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(a, b), point2: v(c, d), point3: v(e, f) }),
                    Seg::Close => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            open = false;
                        }
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close().ok()?;
            Some(g)
        }
    }

    fn brush(&self, paint: &Paint, alpha: f32) -> Option<ID2D1Brush> {
        unsafe {
            let stops = |s: &[(f32, Rgba)]| -> Option<_> {
                let list: Vec<D2D1_GRADIENT_STOP> = s.iter().map(|(t, c)| D2D1_GRADIENT_STOP { position: *t, color: color(*c) }).collect();
                self.rt.CreateGradientStopCollection(&list, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()
            };
            let b: ID2D1Brush = match paint {
                Paint::Solid(c) => self.rt.CreateSolidColorBrush(&color(*c), None).ok()?.into(),
                Paint::Linear { from, to, stops: s } => {
                    let list = stops(s)?;
                    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(from.0, from.1), endPoint: v(to.0, to.1) };
                    self.rt.CreateLinearGradientBrush(&props, None, &list).ok()?.into()
                }
                Paint::Radial { centre, r0, r1, stops: s } => {
                    let list = stops(&Paint::radial_stops(*r0, *r1, s))?;
                    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: v(centre.0, centre.1),
                        gradientOriginOffset: v(0.0, 0.0),
                        radiusX: r1.max(0.01),
                        radiusY: r1.max(0.01),
                    };
                    self.rt.CreateRadialGradientBrush(&props, None, &list).ok()?.into()
                }
                Paint::Focal { focus, centre, r0, r1, stops: s } => {
                    let list = stops(&Paint::radial_stops(*r0, *r1, s))?;
                    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: v(centre.0, centre.1),
                        gradientOriginOffset: v(focus.0 - centre.0, focus.1 - centre.1),
                        radiusX: r1.max(0.01),
                        radiusY: r1.max(0.01),
                    };
                    self.rt.CreateRadialGradientBrush(&props, None, &list).ok()?.into()
                }
            };
            b.SetOpacity(alpha);
            Some(b)
        }
    }
}

impl D2d {
    unsafe fn format(&self, px: f32, weight: u32, mono: bool) -> Option<windows::Win32::Graphics::DirectWrite::IDWriteTextFormat> {
        let face = if mono { w!("Cascadia Mono") } else { w!("Segoe UI Variable Display") };
        self.dw.CreateTextFormat(face, None, DWRITE_FONT_WEIGHT(weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px.max(1.0), w!("")).ok()
    }

    /// The width and height of `text` in that font (DirectWrite falls back per script).
    pub fn measure(&self, text: &str, px: f32, weight: u32, mono: bool) -> (f32, f32) {
        unsafe {
            let Some(f) = self.format(px, weight, mono) else { return (0.0, px) };
            let wide: Vec<u16> = text.encode_utf16().collect();
            let Ok(l) = self.dw.CreateTextLayout(&wide, &f, 1.0e5, 1.0e5) else { return (0.0, px) };
            let mut m = Default::default();
            if l.GetMetrics(&mut m).is_err() {
                return (0.0, px);
            }
            (m.widthIncludingTrailingWhitespace, m.height)
        }
    }

    /// `text` with its top-left at (x, y), unrotated.
    pub fn text_at(&mut self, text: &str, x: f32, y: f32, px: f32, weight: u32, mono: bool, c: Rgba) {
        unsafe {
            let Some(f) = self.format(px, weight, mono) else { return };
            let Some(b) = self.brush(&Paint::Solid(c), 1.0) else { return };
            let wide: Vec<u16> = text.encode_utf16().collect();
            self.rt.SetTransform(&matrix(&Mat::ID));
            let r = D2D_RECT_F { left: x, top: y, right: x + 1.0e5, bottom: y + px * 4.0 };
            self.rt.DrawText(&wide, &f, &r, &b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
}

impl Painter for D2d {
    fn fill(&mut self, path: &Path, paint: &Paint, m: &Mat, alpha: f32, _add: bool) {
        // "lighter" (the eyes' glow spilling out) needs a device context's blend
        // modes, which a DC render target hasn't: drawn over, it is faint anyway.
        let (Some(g), Some(b)) = (self.geometry(path), self.brush(paint, alpha)) else { return };
        unsafe {
            self.rt.SetTransform(&matrix(m));
            self.rt.FillGeometry(&g, &b, None);
        }
    }

    fn stroke(&mut self, path: &Path, paint: &Paint, width: f32, m: &Mat, alpha: f32) {
        let (Some(g), Some(b)) = (self.geometry(path), self.brush(paint, alpha)) else { return };
        unsafe {
            self.rt.SetTransform(&matrix(m));
            self.rt.DrawGeometry(&g, &b, width, self.round.as_ref());
        }
    }

    fn push_clip(&mut self, path: &Path, m: &Mat) {
        unsafe {
            let (Some(g), Ok(layer)) = (self.geometry(path), self.rt.CreateLayer(None)) else {
                // Keep pushes and pops paired: an empty clip of everything.
                if let Ok(layer) = self.rt.CreateLayer(None) {
                    let mut p = params(None);
                    self.rt.PushLayer(&p, &layer);
                    ManuallyDrop::drop(&mut p.geometricMask);
                }
                return;
            };
            self.rt.SetTransform(&matrix(m));
            let mut p = params(Some(g.into()));
            self.rt.PushLayer(&p, &layer);
            ManuallyDrop::drop(&mut p.geometricMask);
        }
    }

    fn stroke_line(&mut self, path: &Path, paint: &Paint, width: f32, m: &Mat, alpha: f32, line: Line) {
        // Dashes scale with the width in Direct2D, so a dashed style is kept per width.
        let key = (line, if line.dash[0] > 0.0 { (width * 64.0) as i32 } else { 0 });
        if !self.styles.iter().any(|(l, _)| *l == key) {
            let cap = if line.round { D2D1_CAP_STYLE_ROUND } else { D2D1_CAP_STYLE_FLAT };
            let dashed = line.dash[0] > 0.0;
            // Direct2D's dashes are in stroke widths; canvas's in pixels.
            let w = width.max(0.01);
            let dashes = [line.dash[0] / w, line.dash[1] / w];
            let style = unsafe {
                self.factory
                    .CreateStrokeStyle(
                        &D2D1_STROKE_STYLE_PROPERTIES {
                            startCap: cap,
                            endCap: cap,
                            dashCap: cap,
                            lineJoin: D2D1_LINE_JOIN_ROUND,
                            miterLimit: 10.0,
                            dashStyle: if dashed { D2D1_DASH_STYLE_CUSTOM } else { D2D1_DASH_STYLE_SOLID },
                            dashOffset: 0.0,
                        },
                        if dashed { Some(&dashes[..]) } else { None },
                    )
                    .ok()
            };
            if self.styles.len() > 32 {
                self.styles.clear();
            }
            self.styles.push((key, style));
        }
        let (Some(g), Some(b)) = (self.geometry(path), self.brush(paint, alpha)) else { return };
        let style = self.styles.iter().find(|(l, _)| *l == key).and_then(|(_, s)| s.clone());
        unsafe {
            self.rt.SetTransform(&matrix(m));
            self.rt.DrawGeometry(&g, &b, width, style.as_ref());
        }
    }

    fn push_group(&mut self, alpha: f32, _m: &Mat) {
        unsafe {
            if let Ok(layer) = self.rt.CreateLayer(None) {
                let mut p = params(None);
                p.opacity = alpha;
                self.rt.PushLayer(&p, &layer);
                ManuallyDrop::drop(&mut p.geometricMask);
            }
        }
    }

    fn pop_clip(&mut self) {
        unsafe { self.rt.PopLayer() };
    }

    fn text(&mut self, text: &str, px: f32, weight: u32, c: Rgba, m: &Mat, alpha: f32) {
        unsafe {
            let Ok(format) = self.dw.CreateTextFormat(w!("Segoe UI"), None, DWRITE_FONT_WEIGHT(weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, px.max(1.0), w!("")) else {
                return;
            };
            let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let Some(b) = self.brush(&Paint::Solid(c), alpha) else { return };
            let wide: Vec<u16> = text.encode_utf16().collect();
            self.rt.SetTransform(&matrix(m));
            let r = D2D_RECT_F { left: -px * 2.0, top: -px, right: px * 2.0, bottom: px };
            self.rt.DrawText(&wide, &format, &r, &b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
}

fn params(mask: Option<ID2D1Geometry>) -> D2D1_LAYER_PARAMETERS {
    D2D1_LAYER_PARAMETERS {
        contentBounds: D2D_RECT_F { left: -1.0e6, top: -1.0e6, right: 1.0e6, bottom: 1.0e6 },
        geometricMask: ManuallyDrop::new(mask),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: matrix(&Mat::ID),
        opacity: 1.0,
        opacityBrush: ManuallyDrop::new(None),
        layerOptions: D2D1_LAYER_OPTIONS_NONE,
    }
}
