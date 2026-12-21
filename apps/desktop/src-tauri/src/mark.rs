// SPDX-License-Identifier: GPL-3.0-or-later
//! The mark in the menu bar: three lamps drawn as thin rings in a triangle. When someone waits,
//! the top lamp fills; in rest hours the lamps give way to a crescent moon. It never shows a
//! number. It is a template image, so macOS draws it in the menu bar's own color (DESIGN.md).

use tauri::image::Image;

/// What the mark says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Nothing waits: three empty rings.
    Idle,
    /// Someone waits: the top lamp fills.
    Waiting,
    /// Rest hours: a crescent moon.
    Rest,
}

/// Points per side of the square image. The menu bar shows it at this height.
const SIDE: f64 = 22.0;
/// Pixels per point: the image carries Retina detail.
const SCALE: f64 = 2.0;
/// The glyph uses the mockup's 22 × 16 grid, lowered to sit in the middle of the image.
const DROP: f64 = 3.1;
/// Menu bar strokes are 1.25pt (DESIGN.md, Shapes).
const STROKE: f64 = 1.25;
/// Samples per side of each pixel, for smooth edges.
const SAMPLES: u32 = 6;

/// Draws the mark as black with alpha, the form macOS expects for a template image.
pub fn image(mark: Mark) -> Image<'static> {
    let side = (SIDE * SCALE) as u32;
    let mut rgba = vec![0u8; (side * side * 4) as usize];
    let per_pixel = f64::from(SAMPLES * SAMPLES);
    for y in 0..side {
        for x in 0..side {
            let mut hits = 0u32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let gx = (f64::from(x) + (f64::from(sx) + 0.5) / f64::from(SAMPLES)) / SCALE;
                    let gy =
                        (f64::from(y) + (f64::from(sy) + 0.5) / f64::from(SAMPLES)) / SCALE - DROP;
                    if covers(mark, gx, gy) {
                        hits += 1;
                    }
                }
            }
            rgba[((y * side + x) * 4 + 3) as usize] =
                (f64::from(hits) * 255.0 / per_pixel).round() as u8;
        }
    }
    Image::new_owned(rgba, side, side)
}

/// True when the point (in mockup units) falls on the mark's ink.
fn covers(mark: Mark, x: f64, y: f64) -> bool {
    let half = STROKE / 2.0;
    let dist = |cx: f64, cy: f64| (x - cx).hypot(y - cy);
    let ring = |cx: f64, cy: f64, r: f64| (dist(cx, cy) - r).abs() <= half;
    match mark {
        Mark::Rest => {
            // The mockup's crescent: a disc of radius 5 at (10.66, 8.34), less a disc of radius
            // 4.31 at (12.45, 6.55). Only its outline is drawn.
            let outer = dist(10.661, 8.339) - 5.0;
            let bite = dist(12.45, 6.55) - 4.313;
            outer.max(-bite).abs() <= half
        }
        Mark::Idle | Mark::Waiting => {
            let top = if mark == Mark::Waiting {
                dist(11.0, 4.2) <= 2.6 + half
            } else {
                ring(11.0, 4.2, 2.6)
            };
            top || ring(6.2, 11.6, 2.6) || ring(15.8, 11.6, 2.6)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(mark: Mark) -> (u32, u64) {
        let img = image(mark);
        let alpha: u64 = img.rgba().chunks(4).map(|p| u64::from(p[3])).sum();
        let colored = img
            .rgba()
            .chunks(4)
            .any(|p| p[0] != 0 || p[1] != 0 || p[2] != 0);
        assert!(!colored, "a template image is black with alpha");
        (img.width(), alpha)
    }

    #[test]
    fn the_mark_is_a_retina_template_at_menu_bar_height() {
        let (width, _) = ink(Mark::Idle);
        assert_eq!(width, 44);
    }

    #[test]
    fn a_waiting_person_fills_the_top_lamp() {
        let (_, idle) = ink(Mark::Idle);
        let (_, waiting) = ink(Mark::Waiting);
        assert!(waiting > idle);
    }

    #[test]
    fn rest_draws_the_moon() {
        let (_, rest) = ink(Mark::Rest);
        assert!(rest > 0);
    }
}
