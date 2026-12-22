//! Straighten and crop. No ML: straightening finds the dominant near-level
//! and near-plumb lines with a structure tensor; crop placement follows a
//! simple saliency map (skin tones, detail, a center bias).
//!
//! Lightroom's crop, measured against its own renders:
//! - CropLeft/CropTop and CropRight/CropBottom are the top-left and
//!   bottom-right corners of the (rotated) crop box, as fractions of the
//!   image in the camera's sensor orientation, not the upright view.
//! - CropAngle is in degrees; positive turns the crop box clockwise, so the
//!   picture turns counterclockwise.

use image::RgbImage;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CropConfig {
    /// Level tilted horizons and verticals.
    pub straighten: bool,
    /// "original" keeps the frame's shape; "4:5", "1:1", "16:9", "3:2", "5:7"
    /// set it (long side follows the photo's own orientation).
    pub aspect: String,
    /// Shift an aspect crop toward the people and detail in the photo.
    #[serde(default = "yes")]
    pub follow_subject: bool,
}

fn yes() -> bool {
    true
}

impl Default for CropConfig {
    fn default() -> Self {
        Self { straighten: false, aspect: "original".into(), follow_subject: true }
    }
}

impl CropConfig {
    pub fn active(&self) -> bool {
        self.straighten || self.aspect != "original"
    }

    /// Long-to-short side ratio, or None to keep the photo's own.
    fn ratio(&self) -> Option<f64> {
        let (a, b) = self.aspect.split_once(':')?;
        let (a, b): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        (a > 0.0 && b > 0.0).then(|| a.max(b) / a.min(b))
    }
}

/// What Retoucan decided for one photo, in the upright view.
#[derive(Debug, Clone, Serialize, Default)]
pub struct CropPlan {
    /// Degrees the photo is tilted clockwise (what straightening undoes).
    pub tilt: f64,
    /// 0..1, how clearly the photo's lines agree on that tilt.
    pub confidence: f64,
    /// Rotation actually applied (0 when not confident or turned off).
    pub angle: f64,
    /// Crop box center as fractions of the upright image.
    pub center: [f64; 2],
    /// Crop box size as fractions of the upright image width and height
    /// (before rotation).
    pub size: [f64; 2],
    /// Where the saliency map puts the subject (fractions).
    pub subject: [f64; 2],
}

/// Below this, a detected tilt isn't trusted.
const MIN_CONFIDENCE: f64 = 0.3;
/// Tilts this small aren't worth a crop.
const MIN_TILT: f64 = 0.25;
/// Tilts beyond this are probably on purpose (or the detector is wrong).
const MAX_TILT: f64 = 5.0;

pub fn plan(img: &RgbImage, cfg: &CropConfig) -> CropPlan {
    let (w, h) = (img.width() as f64, img.height() as f64);
    let gray = to_gray(img);
    let (tilt, confidence) = detect_tilt(&gray, img.width() as usize, img.height() as usize);
    let angle = if cfg.straighten && confidence >= MIN_CONFIDENCE && tilt.abs() >= MIN_TILT && tilt.abs() <= MAX_TILT {
        (tilt * 100.0).round() / 100.0
    } else {
        0.0
    };
    let subject = if cfg.follow_subject && cfg.ratio().is_some() { saliency_center(img) } else { [0.5, 0.5] };

    // Crop box aspect in pixels (width / height).
    let aspect = match cfg.ratio() {
        Some(r) if w >= h => r,
        Some(r) => 1.0 / r,
        None => w / h,
    };
    let t = angle.to_radians().abs();
    let (c, s) = (t.cos(), t.sin());
    // Largest box of this aspect that fits, rotated, anywhere in the frame:
    // its rotated bounding box (cw*c + ch*s, cw*s + ch*c) must fit in w x h.
    let cw = (w / (c + s / aspect)).min(h / (s + c / aspect));
    let ch = cw / aspect;
    let (bx, by) = ((cw * c + ch * s) / 2.0, (cw * s + ch * c) / 2.0);
    // Slide toward the subject as far as the frame allows.
    let slide = |v: f64, half: f64, full: f64| {
        let lo = half.min(full / 2.0);
        v.clamp(lo, (full - half).max(lo))
    };
    let (cx, cy) = (slide(subject[0] * w, bx, w), slide(subject[1] * h, by, h));
    CropPlan { tilt, confidence, angle, center: [cx / w, cy / h], size: [cw / w, ch / h], subject }
}

/// Lightroom develop settings for a plan. `orientation` is the EXIF
/// orientation that turned the sensor image into the upright one.
pub fn settings(p: &CropPlan, upright_w: f64, upright_h: f64, orientation: u16) -> Map<String, Value> {
    let mut m = Map::new();
    let full = p.angle == 0.0 && p.size[0] > 0.999 && p.size[1] > 0.999;
    if full {
        return m;
    }
    // Upright-pixel corners of the crop box, rotated clockwise by angle.
    let (cx, cy) = (p.center[0] * upright_w, p.center[1] * upright_h);
    let (hw, hh) = (p.size[0] * upright_w / 2.0, p.size[1] * upright_h / 2.0);
    let r = p.angle.to_radians();
    let rot = |x: f64, y: f64| (cx + x * r.cos() - y * r.sin(), cy + x * r.sin() + y * r.cos());
    let corners = [rot(-hw, -hh), rot(hw, -hh), rot(hw, hh), rot(-hw, hh)];

    // Into the sensor frame, in sensor pixels.
    let swap = matches!(orientation, 5..=8);
    let (sw, sh) = if swap { (upright_h, upright_w) } else { (upright_w, upright_h) };
    let to_sensor = |(x, y): (f64, f64)| {
        let (u, v) = upright_to_sensor(x / upright_w, y / upright_h, orientation);
        (u * sw, v * sh)
    };
    let s: Vec<(f64, f64)> = corners.iter().map(|&c| to_sensor(c)).collect();
    let center = ((s[0].0 + s[2].0) / 2.0, (s[0].1 + s[2].1) / 2.0);

    // The box's two half-axes in the sensor frame; whichever points most
    // along +x is "right", most along +y is "down".
    let ax = ((s[1].0 - s[0].0) / 2.0, (s[1].1 - s[0].1) / 2.0);
    let ay = ((s[3].0 - s[0].0) / 2.0, (s[3].1 - s[0].1) / 2.0);
    let cands = [ax, (-ax.0, -ax.1), ay, (-ay.0, -ay.1)];
    let right = *cands.iter().max_by(|a, b| (a.0 / norm(**a)).total_cmp(&(b.0 / norm(**b)))).unwrap();
    let down = *cands.iter().max_by(|a, b| (a.1 / norm(**a)).total_cmp(&(b.1 / norm(**b)))).unwrap();
    let tl = (center.0 - right.0 - down.0, center.1 - right.1 - down.1);
    let br = (center.0 + right.0 + down.0, center.1 + right.1 + down.1);
    let angle = right.1.atan2(right.0).to_degrees();

    let r4 = |v: f64| (v * 1e6).round() / 1e6;
    m.insert("CropLeft".into(), json!(r4((tl.0 / sw).clamp(0.0, 1.0))));
    m.insert("CropTop".into(), json!(r4((tl.1 / sh).clamp(0.0, 1.0))));
    m.insert("CropRight".into(), json!(r4((br.0 / sw).clamp(0.0, 1.0))));
    m.insert("CropBottom".into(), json!(r4((br.1 / sh).clamp(0.0, 1.0))));
    m.insert("CropAngle".into(), json!((angle * 100.0).round() / 100.0));
    m.insert("HasCrop".into(), json!(true));
    m.insert("CropConstrainToWarp".into(), json!(0));
    m
}

fn norm(v: (f64, f64)) -> f64 {
    (v.0 * v.0 + v.1 * v.1).sqrt().max(1e-12)
}

/// Inverse of raw::orient for normalized coordinates.
fn upright_to_sensor(x: f64, y: f64, o: u16) -> (f64, f64) {
    match o {
        2 => (1.0 - x, y),
        3 => (1.0 - x, 1.0 - y),
        4 => (x, 1.0 - y),
        5 => (y, x),
        6 => (y, 1.0 - x),
        7 => (1.0 - y, 1.0 - x),
        8 => (1.0 - y, x),
        _ => (x, y),
    }
}

fn to_gray(img: &RgbImage) -> Vec<f32> {
    img.pixels().map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).collect()
}

/// Tilt in degrees (clockwise positive) and a 0..1 confidence.
///
/// Each strongly oriented spot (structure tensor coherence) within 6° of
/// level or plumb votes for its deviation. Verticals are weighted toward the
/// middle of the frame, where lens tilt (keystoning) bends them least.
pub fn detect_tilt(g: &[f32], w: usize, h: usize) -> (f64, f64) {
    if w < 32 || h < 32 {
        return (0.0, 0.0);
    }
    // Sobel gradients.
    let mut jxx = vec![0f32; w * h];
    let mut jxy = vec![0f32; w * h];
    let mut jyy = vec![0f32; w * h];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let p = |dx: isize, dy: isize| g[(y as isize + dy) as usize * w + (x as isize + dx) as usize];
            let gx = (p(1, -1) + 2.0 * p(1, 0) + p(1, 1)) - (p(-1, -1) + 2.0 * p(-1, 0) + p(-1, 1));
            let gy = (p(-1, 1) + 2.0 * p(0, 1) + p(1, 1)) - (p(-1, -1) + 2.0 * p(0, -1) + p(1, -1));
            let i = y * w + x;
            jxx[i] = gx * gx;
            jxy[i] = gx * gy;
            jyy[i] = gy * gy;
        }
    }
    let r = 5;
    let (jxx, jxy, jyy) = (box_blur(&jxx, w, h, r), box_blur(&jxy, w, h, r), box_blur(&jyy, w, h, r));

    const RANGE: f64 = 6.0;
    const BIN: f64 = 0.05;
    let nbins = (2.0 * RANGE / BIN) as usize + 1;
    let mut hist = vec![0f64; nbins];
    let mut energies: Vec<f32> = (0..w * h).step_by(7).map(|i| jxx[i] + jyy[i]).collect();
    energies.sort_by(|a, b| a.total_cmp(b));
    let floor = energies[(energies.len() as f64 * 0.85) as usize].max(1.0);
    let margin = r + 2;
    for y in (margin..h - margin).step_by(2) {
        for x in (margin..w - margin).step_by(2) {
            let i = y * w + x;
            let (a, b, c) = (jxx[i] as f64, jxy[i] as f64, jyy[i] as f64);
            let tr = a + c;
            if tr < floor as f64 {
                continue;
            }
            let coh = ((a - c).powi(2) + 4.0 * b * b).sqrt() / tr;
            if coh < 0.75 {
                continue;
            }
            // Dominant gradient direction, then the line along it.
            let phi = 0.5 * (2.0 * b).atan2(a - c);
            let line = phi.to_degrees() + 90.0;
            // Deviation from the nearest of level / plumb, -45..45.
            let dev = (line + 45.0).rem_euclid(90.0) - 45.0;
            if dev.abs() > RANGE {
                continue;
            }
            let near_vertical = ((line.rem_euclid(180.0)) - 90.0).abs() < 45.0;
            let xf = x as f64 / w as f64;
            let center_w = if near_vertical { (1.0 - 1.6 * (xf - 0.5).abs()).max(0.1) } else { 1.0 };
            let weight = tr.sqrt() * coh * coh * center_w;
            let bin = ((dev + RANGE) / BIN).round() as usize;
            hist[bin.min(nbins - 1)] += weight;
        }
    }
    let total: f64 = hist.iter().sum();
    if total <= 0.0 {
        return (0.0, 0.0);
    }
    // Smooth (sigma 0.15 deg) and take the peak.
    let sigma = 0.15 / BIN;
    let k: Vec<f64> = (-9..=9).map(|i| (-(i as f64).powi(2) / (2.0 * sigma * sigma)).exp()).collect();
    let smooth: Vec<f64> = (0..nbins)
        .map(|i| {
            k.iter()
                .enumerate()
                .map(|(j, kv)| {
                    let idx = i as isize + j as isize - 9;
                    if idx < 0 || idx >= nbins as isize { 0.0 } else { hist[idx as usize] * kv }
                })
                .sum()
        })
        .collect();
    let (peak, _) = smooth.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
    let refine = if peak > 0 && peak < nbins - 1 {
        let (l, c, r) = (smooth[peak - 1], smooth[peak], smooth[peak + 1]);
        let d = l - 2.0 * c + r;
        if d.abs() > 1e-12 { 0.5 * (l - r) / d } else { 0.0 }
    } else {
        0.0
    };
    let tilt = (peak as f64 + refine) * BIN - RANGE;
    // Confidence: how much of the vote sits within 0.5 deg of the peak,
    // compared with an even spread (0.5 / 6 of the range each side).
    let near: f64 = hist
        .iter()
        .enumerate()
        .filter(|(i, _)| ((*i as f64) * BIN - RANGE - tilt).abs() <= 0.5)
        .map(|(_, v)| v)
        .sum();
    let share = near / total;
    let even = 1.0 / (2.0 * RANGE);
    let confidence = ((share - even) / (1.0 - even)).clamp(0.0, 1.0) * 2.0;
    // The image's lines are tilted by `tilt` (y-down, clockwise positive)...
    (tilt, confidence.min(1.0))
}

fn box_blur(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut tmp = vec![0f32; w * h];
    let mut out = vec![0f32; w * h];
    let n = (2 * r + 1) as f32;
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let mut acc: f32 = (0..=r).map(|i| row[i.min(w - 1)]).sum::<f32>() + row[0] * r as f32;
        for x in 0..w {
            tmp[y * w + x] = acc / n;
            let add = row[(x + r + 1).min(w - 1)];
            let sub = row[x.saturating_sub(r)];
            acc += add - sub;
        }
    }
    for x in 0..w {
        let col = |y: usize| tmp[y * w + x];
        let mut acc: f32 = (0..=r).map(|i| col(i.min(h - 1))).sum::<f32>() + col(0) * r as f32;
        for y in 0..h {
            out[y * w + x] = acc / n;
            acc += col((y + r + 1).min(h - 1)) - col(y.saturating_sub(r));
        }
    }
    out
}

/// Rough "where's the subject": skin-toned pixels count most, then local
/// detail, all pulled toward the middle. Returns fractions of width, height.
pub fn saliency_center(img: &RgbImage) -> [f64; 2] {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let step = ((w.max(h) / 160).max(1)) as u32;
    let gray = to_gray(img);
    let (mut sx, mut sy, mut sw) = (0.0f64, 0.0f64, 0.0f64);
    for y in (step..img.height() - step).step_by(step as usize) {
        for x in (step..img.width() - step).step_by(step as usize) {
            let p = img.get_pixel(x, y);
            let (r, g, b) = (p[0] as f64, p[1] as f64, p[2] as f64);
            // YCbCr skin box (Chai & Ngan), loosened a little for warm light.
            let cb = 128.0 - 0.168736 * r - 0.331264 * g + 0.5 * b;
            let cr = 128.0 + 0.5 * r - 0.418688 * g - 0.081312 * b;
            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
            let skin = (77.0..=130.0).contains(&cb) && (133.0..=178.0).contains(&cr) && luma > 40.0;
            let i = y as usize * w + x as usize;
            let s = step as usize;
            let detail = ((gray[i + s] - gray[i - s]).abs() + (gray[i + s * w] - gray[i - s * w]).abs()) as f64 / 255.0;
            let (xf, yf) = (x as f64 / w as f64, y as f64 / h as f64);
            // Faces tend to sit in the upper middle of a frame.
            let prior = (-((xf - 0.5).powi(2) / 0.08 + (yf - 0.42).powi(2) / 0.1)).exp();
            let v = (if skin { 1.0 } else { 0.0 } + 0.6 * detail) * (0.3 + prior);
            sx += v * xf;
            sy += v * yf;
            sw += v;
        }
    }
    if sw <= 1e-9 {
        return [0.5, 0.5];
    }
    // Lean halfway back to the middle: a centroid overshoots on busy edges.
    [0.5 + (sx / sw - 0.5) * 0.7, 0.5 + (sy / sw - 0.5) * 0.7]
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    /// Horizontal stripes rotated clockwise by `deg`.
    fn stripes(w: u32, h: u32, deg: f64) -> RgbImage {
        let t = deg.to_radians();
        RgbImage::from_fn(w, h, |x, y| {
            let (xc, yc) = (x as f64 - w as f64 / 2.0, y as f64 - h as f64 / 2.0);
            // Undo the rotation to find the stripe coordinate.
            let v = -xc * t.sin() + yc * t.cos();
            let c = (130.0 + 70.0 * (std::f64::consts::PI * v / 18.0).sin()) as u8;
            Rgb([c, c, c])
        })
    }

    #[test]
    fn finds_tilt() {
        for deg in [-3.0, -1.2, 0.0, 0.7, 2.5] {
            let img = stripes(600, 400, deg);
            let g = to_gray(&img);
            let (t, conf) = detect_tilt(&g, 600, 400);
            assert!((t - deg).abs() < 0.15, "wanted {deg}, got {t}");
            assert!(conf > 0.5, "confidence {conf} for {deg}");
        }
    }

    #[test]
    fn noise_is_not_confident() {
        let mut s: u32 = 1;
        let img = RgbImage::from_fn(400, 300, |_, _| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            let c = (s >> 24) as u8;
            Rgb([c, c, c])
        });
        let (_, conf) = detect_tilt(&to_gray(&img), 400, 300);
        assert!(conf < MIN_CONFIDENCE, "confidence {conf}");
    }

    /// Lightroom's own numbers from the test crop: TL (0.1, 0.2), BR
    /// (0.7, 0.9), angle 4, on a 3:2 photo in both orientations.
    #[test]
    fn matches_lightroom_convention() {
        let (sw, sh) = (1.5, 1.0);
        let (tl, br, ang) = ((0.1 * sw, 0.2 * sh), (0.7 * sw, 0.9 * sh), 4f64);
        let c = ((tl.0 + br.0) / 2.0, (tl.1 + br.1) / 2.0);
        // Half-diagonal, de-rotated, gives the half-extents.
        let (dx, dy) = ((br.0 - tl.0) / 2.0, (br.1 - tl.1) / 2.0);
        let r = (-ang).to_radians();
        let (hw, hh) = (dx * r.cos() - dy * r.sin(), dx * r.sin() + dy * r.cos());
        for o in [1u16, 8, 6, 3] {
            let swap = matches!(o, 5..=8);
            let (uw, uh) = if swap { (sh, sw) } else { (sw, sh) };
            // Sensor center into upright fractions.
            let (u, v) = sensor_to_upright(c.0 / sw, c.1 / sh, o);
            let (pw, ph) = if swap { (hh * 2.0 / uw, hw * 2.0 / uh) } else { (hw * 2.0 / uw, hh * 2.0 / uh) };
            let plan = CropPlan { angle: ang, center: [u, v], size: [pw, ph], ..Default::default() };
            let s = settings(&plan, uw, uh, o);
            let get = |k: &str| s[k].as_f64().unwrap();
            for (k, want) in [("CropLeft", 0.1), ("CropTop", 0.2), ("CropRight", 0.7), ("CropBottom", 0.9), ("CropAngle", 4.0)] {
                assert!((get(k) - want).abs() < 1e-3, "orientation {o}: {k} = {} want {want}", get(k));
            }
        }
    }

    fn sensor_to_upright(x: f64, y: f64, o: u16) -> (f64, f64) {
        match o {
            3 => (1.0 - x, 1.0 - y),
            6 => (1.0 - y, x),
            8 => (y, 1.0 - x),
            _ => (x, y),
        }
    }

    #[test]
    fn straighten_crop_fits() {
        let img = stripes(600, 400, 2.0);
        let p = plan(&img, &CropConfig { straighten: true, ..Default::default() });
        assert!((p.angle - 2.0).abs() < 0.15);
        // Same aspect as the frame, and a little smaller.
        assert!((p.size[0] - p.size[1]).abs() < 1e-9);
        assert!(p.size[0] < 1.0 && p.size[0] > 0.9);
    }

    #[test]
    fn aspect_crop_shape() {
        let img = stripes(600, 400, 0.0);
        let p = plan(&img, &CropConfig { straighten: false, aspect: "4:5".into(), follow_subject: false });
        let (pw, ph) = (p.size[0] * 600.0, p.size[1] * 400.0);
        assert!((pw / ph - 1.25).abs() < 1e-6);
        assert!((ph - 400.0).abs() < 1e-6);
    }
}
