//! Page geometry: conversion between PDF user space and "display space".
//!
//! Display space: origin at the top-left corner of the visible page (CropBox),
//! x to the right, y downward, unit = PDF point, with the page rotation
//! (page /Rotate + view rotation) already applied. The UI only ever works in
//! display space; every conversion to PDF coordinates happens here.

use serde::{Deserialize, Serialize};

pub type Matrix = [f32; 6];

pub const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct PageGeom {
    /// Visible box in user space: [x0, y0, x1, y1] (normalized).
    pub crop: [f32; 4],
    /// Total clockwise display rotation in degrees (0, 90, 180, 270).
    pub rot: i32,
}

pub fn norm_rot(r: i64) -> i32 {
    (((r % 360) + 360) % 360 / 90 * 90) as i32
}

pub fn norm_rect(r: [f32; 4]) -> [f32; 4] {
    [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])]
}

impl PageGeom {
    pub fn uw(&self) -> f32 {
        self.crop[2] - self.crop[0]
    }
    pub fn uh(&self) -> f32 {
        self.crop[3] - self.crop[1]
    }
    /// Size of the page as displayed (rotation applied).
    pub fn display_size(&self) -> (f32, f32) {
        if self.rot % 180 == 0 {
            (self.uw(), self.uh())
        } else {
            (self.uh(), self.uw())
        }
    }
    pub fn to_display(&self, x: f32, y: f32) -> (f32, f32) {
        let u0 = x - self.crop[0];
        let v0 = self.crop[3] - y;
        let (w, h) = (self.uw(), self.uh());
        match self.rot {
            90 => (h - v0, u0),
            180 => (w - u0, h - v0),
            270 => (v0, w - u0),
            _ => (u0, v0),
        }
    }
    pub fn to_user(&self, u: f32, v: f32) -> (f32, f32) {
        let (w, h) = (self.uw(), self.uh());
        let (u0, v0) = match self.rot {
            90 => (v, h - u),
            180 => (w - u, h - v),
            270 => (w - v, u),
            _ => (u, v),
        };
        (u0 + self.crop[0], self.crop[3] - v0)
    }
    /// User-space rect -> display rect [left, top, right, bottom].
    pub fn rect_to_display(&self, r: [f32; 4]) -> [f32; 4] {
        let a = self.to_display(r[0], r[1]);
        let b = self.to_display(r[2], r[3]);
        [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]
    }
    /// Display rect [l, t, r, b] -> normalized user-space rect.
    pub fn rect_to_user(&self, r: [f32; 4]) -> [f32; 4] {
        let a = self.to_user(r[0], r[1]);
        let b = self.to_user(r[2], r[3]);
        norm_rect([a.0, a.1, b.0, b.1])
    }
    pub fn vec_to_user(&self, du: f32, dv: f32) -> (f32, f32) {
        let o = self.to_user(0.0, 0.0);
        let p = self.to_user(du, dv);
        (p.0 - o.0, p.1 - o.1)
    }
    pub fn pt_to_user(&self, p: [f32; 2]) -> [f32; 2] {
        let (x, y) = self.to_user(p[0], p[1]);
        [x, y]
    }
    pub fn pt_to_display(&self, p: [f32; 2]) -> [f32; 2] {
        let (x, y) = self.to_display(p[0], p[1]);
        [x, y]
    }
    /// Matrix mapping a local, upright box coordinate system to user space.
    /// Local origin = bottom-left corner of the display rect `r` ([l,t,r,b]),
    /// local x = display right, local y = display up. Units are points.
    pub fn box_matrix(&self, r: [f32; 4]) -> Matrix {
        let (l, b) = (r[0], r[3]);
        let o = self.to_user(l, b);
        let ex = self.to_user(l + 1.0, b);
        let ey = self.to_user(l, b - 1.0);
        [ex.0 - o.0, ex.1 - o.1, ey.0 - o.0, ey.1 - o.1, o.0, o.1]
    }
}

pub fn mat_mul(a: &Matrix, b: &Matrix) -> Matrix {
    // a then b (PDF convention: [a] x [b])
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

pub fn mat_apply(m: &Matrix, x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

pub fn mat_invert(m: &Matrix) -> Option<Matrix> {
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-12 {
        return None;
    }
    let a = m[3] / det;
    let b = -m[1] / det;
    let c = -m[2] / det;
    let d = m[0] / det;
    let e = -(m[4] * a + m[5] * c);
    let f = -(m[4] * b + m[5] * d);
    Some([a, b, c, d, e, f])
}

/// Bounding box of a rect transformed by a matrix.
pub fn mat_rect_bbox(m: &Matrix, r: [f32; 4]) -> [f32; 4] {
    let pts = [
        mat_apply(m, r[0], r[1]),
        mat_apply(m, r[2], r[1]),
        mat_apply(m, r[0], r[3]),
        mat_apply(m, r[2], r[3]),
    ];
    let mut out = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (x, y) in pts {
        out[0] = out[0].min(x);
        out[1] = out[1].min(y);
        out[2] = out[2].max(x);
        out[3] = out[3].max(y);
    }
    out
}

pub fn rot_matrix(deg: f32) -> Matrix {
    let r = deg.to_radians();
    let (s, c) = r.sin_cos();
    [c, s, -s, c, 0.0, 0.0]
}

pub fn translate(tx: f32, ty: f32) -> Matrix {
    [1.0, 0.0, 0.0, 1.0, tx, ty]
}

pub fn scale(sx: f32, sy: f32) -> Matrix {
    [sx, 0.0, 0.0, sy, 0.0, 0.0]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        for rot in [0, 90, 180, 270] {
            let g = PageGeom { crop: [10.0, 20.0, 610.0, 820.0], rot };
            for (x, y) in [(10.0, 20.0), (300.0, 500.0), (610.0, 820.0)] {
                let (u, v) = g.to_display(x, y);
                let (x2, y2) = g.to_user(u, v);
                assert!((x - x2).abs() < 1e-3 && (y - y2).abs() < 1e-3, "rot {rot}");
            }
            let (w, h) = g.display_size();
            let tl = g.to_display(10.0, 820.0);
            if rot == 0 {
                assert_eq!(tl, (0.0, 0.0));
                assert_eq!((w, h), (600.0, 800.0));
            }
            let m = g.box_matrix([100.0, 50.0, 200.0, 80.0]);
            let p = mat_apply(&m, 0.0, 0.0);
            let d = g.to_display(p.0, p.1);
            assert!((d.0 - 100.0).abs() < 1e-3 && (d.1 - 80.0).abs() < 1e-3);
            let p = mat_apply(&m, 100.0, 30.0);
            let d = g.to_display(p.0, p.1);
            assert!((d.0 - 200.0).abs() < 1e-3 && (d.1 - 50.0).abs() < 1e-3);
        }
    }
}
