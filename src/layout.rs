use serde::{Deserialize, Serialize};

pub type TabId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rc4 {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rc4 {
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    Row,
    Col,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Down,
    Up,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Node {
    Leaf(TabId),
    Split { axis: Axis, ratio: f32, a: Box<Node>, b: Box<Node> },
}

impl Node {
    pub fn leaves(&self) -> Vec<TabId> {
        match self {
            Node::Leaf(t) => vec![*t],
            Node::Split { a, b, .. } => {
                let mut v = a.leaves();
                v.extend(b.leaves());
                v
            }
        }
    }

    pub fn contains(&self, id: TabId) -> bool {
        match self {
            Node::Leaf(t) => *t == id,
            Node::Split { a, b, .. } => a.contains(id) || b.contains(id),
        }
    }

    pub fn rects(&self, r: Rc4) -> Vec<(TabId, Rc4)> {
        match self {
            Node::Leaf(t) => vec![(*t, r)],
            Node::Split { axis, ratio, a, b } => {
                let (ra, rb) = cut(r, *axis, *ratio);
                let mut v = a.rects(ra);
                v.extend(b.rects(rb));
                v
            }
        }
    }

    pub fn replace(&mut self, old: TabId, new: TabId) -> bool {
        match self {
            Node::Leaf(t) if *t == old => {
                *t = new;
                true
            }
            Node::Leaf(_) => false,
            Node::Split { a, b, .. } => a.replace(old, new) || b.replace(old, new),
        }
    }

    pub fn split(&mut self, target: TabId, new: TabId, axis: Axis) -> bool {
        match self {
            Node::Leaf(t) if *t == target => {
                *self = Node::Split {
                    axis,
                    ratio: 0.5,
                    a: Box::new(Node::Leaf(target)),
                    b: Box::new(Node::Leaf(new)),
                };
                true
            }
            Node::Leaf(_) => false,
            Node::Split { a, b, .. } => a.split(target, new, axis) || b.split(target, new, axis),
        }
    }

    pub fn without(self, id: TabId) -> Option<Node> {
        match self {
            Node::Leaf(t) => (t != id).then_some(Node::Leaf(t)),
            Node::Split { axis, ratio, a, b } => match (a.without(id), b.without(id)) {
                (Some(a), Some(b)) => {
                    Some(Node::Split { axis, ratio, a: Box::new(a), b: Box::new(b) })
                }
                (a, b) => a.or(b),
            },
        }
    }

    pub fn neighbor(&self, from: TabId, side: Side, area: Rc4) -> Option<TabId> {
        let rects = self.rects(area);
        let f = rects.iter().find(|(t, _)| *t == from)?.1;
        let overlap = |a0: i32, a1: i32, b0: i32, b1: i32| a1.min(b1) - a0.max(b0);
        rects
            .iter()
            .filter(|(t, _)| *t != from)
            .filter_map(|(t, r)| {
                let (dist, ov) = match side {
                    Side::Left => (f.x - (r.x + r.w), overlap(f.y, f.y + f.h, r.y, r.y + r.h)),
                    Side::Right => (r.x - (f.x + f.w), overlap(f.y, f.y + f.h, r.y, r.y + r.h)),
                    Side::Up => (f.y - (r.y + r.h), overlap(f.x, f.x + f.w, r.x, r.x + r.w)),
                    Side::Down => (r.y - (f.y + f.h), overlap(f.x, f.x + f.w, r.x, r.x + r.w)),
                };
                (dist >= 0 && ov > 0).then_some((dist, -ov, *t))
            })
            .min()
            .map(|x| x.2)
    }

    pub fn resize(&mut self, id: TabId, side: Side, step: f32) -> bool {
        let Node::Split { axis, ratio, a, b } = self else { return false };
        let child = if a.contains(id) {
            a
        } else if b.contains(id) {
            b
        } else {
            return false;
        };
        if child.resize(id, side, step) {
            return true;
        }
        let delta = match (*axis, side) {
            (Axis::Row, Side::Left) | (Axis::Col, Side::Up) => -step,
            (Axis::Row, Side::Right) | (Axis::Col, Side::Down) => step,
            _ => return false,
        };
        *ratio = (*ratio + delta).clamp(0.1, 0.9);
        true
    }
}

pub fn fit_tabs(n: usize, focus: usize, avail: i32, min: i32, max: i32) -> (usize, usize, i32) {
    let avail = avail.max(min);
    let count = n.min((avail / min) as usize).max(1);
    let first = (focus + 1).saturating_sub(count).min(n.saturating_sub(count));
    (first, count, (avail / count as i32).min(max))
}

pub fn tab_widths(n: usize, focus: usize, avail: i32, u: i32) -> (usize, usize, i32, i32) {
    let (small, big) = (u * 3 / 2, u * 5 / 2);
    let even = (avail / n.max(1) as i32).min(u * 10);
    if even >= big {
        return (0, n, even, even);
    }
    let (first, count, _) = fit_tabs(n, focus, avail - (big - small), small, u * 10);
    if count <= 1 {
        let w = avail.clamp(small, u * 10);
        return (first, count, w, w);
    }
    (first, count, big, ((avail - big) / (count as i32 - 1)).min(big))
}

pub fn tab_page(n: usize, first: usize, show: Option<usize>, avail: i32, u: i32) -> (usize, usize, i32) {
    let count = n.min((avail / (u * 10)).max(1) as usize);
    let first = show.map_or(first, |s| first.min(s).max((s + 1).saturating_sub(count))).min(n - count);
    (first, count, (avail / count.max(1) as i32).clamp(u * 3 / 2, u * 10))
}

fn cut(r: Rc4, axis: Axis, ratio: f32) -> (Rc4, Rc4) {
    match axis {
        Axis::Row => {
            let w = (r.w as f32 * ratio).round() as i32;
            (Rc4 { w, ..r }, Rc4 { x: r.x + w, w: r.w - w, ..r })
        }
        Axis::Col => {
            let h = (r.h as f32 * ratio).round() as i32;
            (Rc4 { h, ..r }, Rc4 { y: r.y + h, h: r.h - h, ..r })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const AREA: Rc4 = Rc4 { x: 0, y: 0, w: 1000, h: 800 };

    fn sample() -> Node {
        let mut n = Node::Leaf(1);
        assert!(n.split(1, 2, Axis::Row));
        assert!(n.split(2, 3, Axis::Col));
        n
    }

    #[test]
    fn rects_tile_the_area() {
        let r = sample().rects(AREA);
        assert_eq!(r.iter().map(|x| x.1.w * x.1.h).sum::<i32>(), 1000 * 800);
        assert_eq!(r[2], (3, Rc4 { x: 500, y: 400, w: 500, h: 400 }));
    }

    #[test]
    fn tabs_shrink_then_scroll() {
        assert_eq!(fit_tabs(2, 0, 1000, 50, 240), (0, 2, 240));
        assert_eq!(fit_tabs(10, 0, 1000, 50, 240), (0, 10, 100));
        assert_eq!(fit_tabs(40, 39, 1000, 50, 240), (20, 20, 50));
        assert_eq!(fit_tabs(40, 3, 1000, 50, 240), (0, 20, 50));
        assert_eq!(fit_tabs(5, 4, -10, 50, 240), (4, 1, 50));
    }

    #[test]
    fn other_tabs_are_a_third() {
        assert_eq!(tab_widths(1, 0, 1000, 21), (0, 1, 210, 210));
        assert_eq!(tab_widths(4, 0, 1000, 21), (0, 4, 210, 210));
        assert_eq!(tab_widths(5, 0, 1000, 21), (0, 5, 200, 200));
        assert_eq!(tab_widths(10, 3, 1000, 21), (0, 10, 100, 100));
        assert_eq!(tab_widths(25, 3, 1000, 21), (0, 25, 52, 39));
        let w: Vec<_> = (1..30).map(|n| tab_widths(n, 0, 1000, 21)).filter(|w| w.1 > 1).map(|w| w.3).collect();
        assert!(w.windows(2).all(|w| w[0] >= w[1]));
        for avail in (0..2000).step_by(7) {
            for n in 1..60 {
                let (first, c, full, small) = tab_widths(n, n - 1, avail, 21);
                assert!(first + c == n && c > 0 && full >= small && small >= 31, "{avail} {n}");
                assert!(c == 1 || full + (c as i32 - 1) * small <= avail, "{avail} {n}");
            }
        }
    }

    #[test]
    fn many_tabs_are_paged() {
        assert_eq!(tab_page(4, 0, Some(3), 1000, 21), (0, 4, 210));
        assert_eq!(tab_page(40, 0, Some(39), 1000, 21), (36, 4, 210));
        assert_eq!(tab_page(40, 25, Some(27), 1000, 21), (25, 4, 210));
        assert_eq!(tab_page(40, 25, Some(3), 1000, 21), (3, 4, 210));
        assert_eq!(tab_page(40, 99, None, 1000, 21).0, 36);
        assert_eq!(tab_page(3, 2, Some(0), 100, 21), (0, 1, 100));
        assert_eq!(tab_page(3, 2, Some(0), 0, 21), (0, 1, 31));
    }

    #[test]
    fn neighbors() {
        let n = sample();
        assert_eq!(n.neighbor(1, Side::Right, AREA), Some(2));
        assert_eq!(n.neighbor(3, Side::Left, AREA), Some(1));
        assert_eq!(n.neighbor(2, Side::Down, AREA), Some(3));
        assert_eq!(n.neighbor(3, Side::Up, AREA), Some(2));
        assert_eq!(n.neighbor(1, Side::Left, AREA), None);
        assert_eq!(n.neighbor(1, Side::Down, AREA), None);
    }

    #[test]
    fn removal_collapses() {
        let n = sample().without(2).unwrap();
        assert_eq!(n.leaves(), vec![1, 3]);
        let n = n.without(1).unwrap();
        assert_eq!(n, Node::Leaf(3));
        assert!(n.without(3).is_none());
    }

    #[test]
    fn resize_moves_the_right_border() {
        let mut n = sample();
        assert!(n.resize(3, Side::Up, 0.1));
        assert_eq!(n.rects(AREA)[1].1.h, 320);
        assert!(n.resize(3, Side::Left, 0.1));
        assert_eq!(n.rects(AREA)[0].1.w, 400);
        assert!(!n.resize(1, Side::Up, 0.1));
        for _ in 0..50 {
            n.resize(1, Side::Left, 0.1);
        }
        assert_eq!(n.rects(AREA)[0].1.w, 100);
    }
}
