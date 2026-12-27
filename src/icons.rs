use crate::layout::Rc4;
use crate::ui::Painter;
use windows::Win32::Graphics::GdiPlus::*;

type P = (f32, f32);

#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Back,
    Forward,
    Reload,
    Stop,
    Puzzle,
    Download,
    Books,
    Menu,
    Star,
    StarOn,
    Video,
    Home,
}

enum Op {
    Line(Vec<P>),
    Arc(P, f32, f32, f32),
    Close,
    Next,
}
use Op::*;

fn ops(s: Shape) -> (Vec<Op>, Vec<Op>) {
    let star = |x: f32, y: f32, r: f32| {
        let at = |i: i32| {
            let (a, d) = ((i as f32 * 36.0 - 90.0).to_radians(), if i % 2 == 0 { r } else { r * 0.47 });
            (x + d * a.cos(), y + d * a.sin())
        };
        Line((0..10).map(at).collect())
    };
    match s {
        Shape::Back => (vec![Line(vec![(14.2, 8.0), (2.0, 8.0)]), Next, Line(vec![(7.6, 2.2), (1.8, 8.0), (7.6, 13.8)])], vec![]),
        Shape::Forward => (vec![Line(vec![(1.8, 8.0), (14.0, 8.0)]), Next, Line(vec![(8.4, 2.2), (14.2, 8.0), (8.4, 13.8)])], vec![]),
        Shape::Reload => (
            vec![Arc((7.6, 8.2), 6.0, 28.0, 290.0), Next, Line(vec![(14.2, 1.6), (14.2, 6.2), (9.6, 6.2)])],
            vec![Line(vec![(14.2, 2.4), (14.2, 6.2), (10.4, 6.2)]), Close],
        ),
        Shape::Stop => (vec![Line(vec![(3.0, 3.0), (13.0, 3.0), (13.0, 13.0), (3.0, 13.0)]), Close], vec![]),
        Shape::Home => (vec![Line(vec![(1.4, 8.2), (8.0, 2.0), (14.6, 8.2)]), Next, Line(vec![(3.4, 6.8), (3.4, 14.2), (6.4, 14.2), (6.4, 9.8), (9.6, 9.8), (9.6, 14.2), (12.6, 14.2), (12.6, 6.8)])], vec![]),
        Shape::Puzzle => (
            vec![
                Line(vec![(1.4, 7.4), (1.4, 3.2), (13.2, 3.2), (13.2, 14.8), (1.4, 14.8), (1.4, 10.6)]),
                Arc((1.4, 9.0), 1.6, 90.0, -180.0),
                Close,
            ],
            vec![Arc((7.3, 3.0), 2.0, 180.0, 180.0), Close, Arc((13.4, 9.0), 2.0, 270.0, 180.0), Close],
        ),
        Shape::Download => (
            vec![
                Line(vec![(8.0, 1.4), (8.0, 9.4)]), Next, Line(vec![(4.9, 6.8), (8.0, 9.8), (11.1, 6.8)]), Next,
                Line(vec![(1.6, 11.0), (1.6, 13.0)]), Arc((3.0, 13.0), 1.4, 180.0, -90.0), Arc((13.0, 13.0), 1.4, 90.0, -90.0), Line(vec![(14.4, 13.0), (14.4, 11.0)]),
            ],
            vec![Line(vec![(4.9, 6.8), (8.0, 9.8), (11.1, 6.8), (8.0, 7.8)]), Close],
        ),
        Shape::Books => (
            vec![star(8.0, 6.0, 5.4), Close, Line(vec![(1.6, 11.6), (1.6, 13.4)]), Arc((2.8, 13.4), 1.2, 180.0, -90.0), Arc((13.2, 13.4), 1.2, 90.0, -90.0), Line(vec![(14.4, 13.4), (14.4, 11.6)])],
            vec![],
        ),
        Shape::Menu => (vec![], [2.6, 8.0, 13.4].into_iter().flat_map(|x| [Arc((x, 8.0), 1.35, 0.0, 360.0), Close]).collect()),
        Shape::Star => (vec![star(8.0, 8.6, 7.0), Close], vec![]),
        Shape::Video => (
            vec![
                Line(vec![(3.4, 2.8), (12.6, 2.8)]), Arc((12.6, 4.8), 2.0, 270.0, 90.0), Line(vec![(14.6, 4.8), (14.6, 11.2)]), Arc((12.6, 11.2), 2.0, 0.0, 90.0),
                Line(vec![(12.6, 13.2), (3.4, 13.2)]), Arc((3.4, 11.2), 2.0, 90.0, 90.0), Line(vec![(1.4, 11.2), (1.4, 4.8)]), Arc((3.4, 4.8), 2.0, 180.0, 90.0), Close,
            ],
            vec![Line(vec![(6.4, 5.4), (6.4, 10.6), (10.8, 8.0)]), Close],
        ),
        Shape::StarOn => (vec![star(8.0, 8.6, 7.0), Close], vec![star(8.0, 8.6, 7.0), Close]),
    }
}

pub fn draw(p: &Painter, r: Rc4, s: Shape, c: [u8; 3]) {
    draw_sized(p, r, s, c, (p.f.lh * 4 / 5).max(12));
}

pub fn draw_sized(p: &Painter, r: Rc4, s: Shape, c: [u8; 3], size: i32) {
    let size = size as f32;
    let k = size / 16.0;
    let (ox, oy) = (((r.x * 2 + r.w) as f32 - size) / 2.0, ((r.y * 2 + r.h) as f32 - size) / 2.0);
    let (ox, oy) = (ox.floor(), oy.floor());
    let color = 0xFF00_0000 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
    let (line, fill) = ops(s);
    unsafe {
        let mut g = std::ptr::null_mut();
        GdipCreateFromHDC(p.dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        for (list, filled) in [(fill, true), (line, false)] {
            let mut path = std::ptr::null_mut();
            GdipCreatePath(FillModeWinding, &mut path);
            for o in &list {
                match o {
                    Line(v) => {
                        for w in v.windows(2) {
                            GdipAddPathLine(path, ox + w[0].0 * k, oy + w[0].1 * k, ox + w[1].0 * k, oy + w[1].1 * k);
                        }
                    }
                    Arc(m, d, a, b) => {
                        GdipAddPathArc(path, ox + (m.0 - d) * k, oy + (m.1 - d) * k, d * 2.0 * k, d * 2.0 * k, *a, *b);
                    }
                    Close => {
                        GdipClosePathFigure(path);
                    }
                    Next => {
                        GdipStartPathFigure(path);
                    }
                }
            }
            if filled {
                let mut b = std::ptr::null_mut();
                GdipCreateSolidFill(color, &mut b);
                GdipFillPath(g, b as *mut GpBrush, path);
                GdipDeleteBrush(b as *mut GpBrush);
            } else {
                let mut pen = std::ptr::null_mut();
                GdipCreatePen1(color, 1.5 * k, UnitPixel, &mut pen);
                GdipSetPenStartCap(pen, LineCapRound);
                GdipSetPenEndCap(pen, LineCapRound);
                GdipSetPenLineJoin(pen, LineJoinRound);
                GdipDrawPath(g, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
        }
        GdipDeleteGraphics(g);
    }
}
