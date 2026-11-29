//! Formation toolkit (TRA-33): stamps, rotate/mirror, measure, fill, unlimited undo/redo and
//! shareable template codes. Every edit goes through [`Editor`], which snapshots for undo.
use crate::army::{in_field, Army, Placement, FIELD_MAX, FIELD_MIN, MIN_SPACING};

/// Spacing used by stamps and fills.
pub const STAMP_SPACING: i32 = MIN_SPACING + 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Stamp {
    /// Single rank, `n` units wide.
    Line(u32),
    /// `w` x `h` block.
    Block(u32, u32),
    /// Triangle with `rows` ranks, apex pointing right (toward the enemy).
    Wedge(u32),
    /// Ring of radius `r` world units.
    Ring(u32),
}

/// Positions for a stamp centred on `(cx, cy)`.
pub fn stamp_positions(stamp: Stamp, cx: i32, cy: i32) -> Vec<(i32, i32)> {
    let s = STAMP_SPACING;
    let mut out = Vec::new();
    match stamp {
        Stamp::Line(n) => {
            let n = n as i32;
            for i in 0..n {
                out.push((cx, cy + (i - (n - 1) / 2) * s));
            }
        }
        Stamp::Block(w, h) => {
            let (w, h) = (w as i32, h as i32);
            for i in 0..w {
                for j in 0..h {
                    out.push((cx + (i - (w - 1) / 2) * s, cy + (j - (h - 1) / 2) * s));
                }
            }
        }
        Stamp::Wedge(rows) => {
            let rows = rows as i32;
            for r in 0..rows {
                // Rank r (from the base) has `rows - r` units; ranks advance toward +x.
                let n = rows - r;
                for i in 0..n {
                    out.push((cx + (r - (rows - 1) / 2) * s, cy + (i - (n - 1) / 2) * s));
                }
            }
        }
        Stamp::Ring(r) => {
            let r = r.max(s as u32) as f32;
            let n = ((2.0 * std::f32::consts::PI * r) / s as f32)
                .floor()
                .max(3.0) as i32;
            for i in 0..n {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                out.push((
                    cx + (a.cos() * r).round() as i32,
                    cy + (a.sin() * r).round() as i32,
                ));
            }
        }
    }
    out
}

/// Distance and width measured between two points, in world units and in unit-widths.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure {
    pub distance: f32,
    pub units_across: u32,
}

pub fn measure(a: (i32, i32), b: (i32, i32)) -> Measure {
    let d = (((a.0 - b.0).pow(2) + (a.1 - b.1).pow(2)) as f32).sqrt();
    Measure {
        distance: d,
        units_across: (d / STAMP_SPACING as f32).floor() as u32 + 1,
    }
}

/// Bounding extent (width = x, depth = y) of the army, if any.
pub fn army_extent(a: &Army) -> Option<(i32, i32)> {
    let minx = a.units.iter().map(|u| u.x).min()?;
    let maxx = a.units.iter().map(|u| u.x).max()?;
    let miny = a.units.iter().map(|u| u.y).min()?;
    let maxy = a.units.iter().map(|u| u.y).max()?;
    Some((maxx - minx, maxy - miny))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Flip left-right (x).
    Horizontal,
    /// Flip top-bottom (y).
    Vertical,
}

#[derive(Debug, Default)]
pub struct Editor {
    pub army: Army,
    undo: Vec<Vec<Placement>>,
    redo: Vec<Vec<Placement>>,
}

impl Editor {
    pub fn new(army: Army) -> Self {
        Self {
            army,
            ..Default::default()
        }
    }
    fn push_undo(&mut self) {
        self.undo.push(self.army.units.clone());
        self.redo.clear();
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    /// Unlimited undo depth.
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        self.redo
            .push(std::mem::replace(&mut self.army.units, prev));
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo
            .push(std::mem::replace(&mut self.army.units, next));
        true
    }

    /// Record the army as it is now as one undo step (used after a brush stroke, which edits `army` live).
    pub fn commit_before(&mut self, before: Vec<Placement>) {
        self.undo.push(before);
        self.redo.clear();
    }

    /// Place a stamp. Overlapping/out-of-field/over-budget units are skipped; returns number placed.
    pub fn apply_stamp(
        &mut self,
        kind: u8,
        stamp: Stamp,
        cx: i32,
        cy: i32,
        budget_left: u32,
        costs: &[u32],
    ) -> usize {
        self.push_undo();
        let n = self.place_all(kind, &stamp_positions(stamp, cx, cy), budget_left, costs);
        if n == 0 {
            self.undo.pop(); // nothing changed
        }
        n
    }

    fn place_all(&mut self, kind: u8, pts: &[(i32, i32)], mut budget: u32, costs: &[u32]) -> usize {
        let cost = costs[kind as usize];
        let mut n = 0;
        for &(x, y) in pts {
            if cost > budget {
                break;
            }
            if self.army.try_add(Placement { kind, x, y }) {
                budget -= cost;
                n += 1;
            }
        }
        n
    }

    /// Fill the axis-aligned rectangle with a hex-packed lattice of `kind`.
    pub fn fill_rect(
        &mut self,
        kind: u8,
        a: (i32, i32),
        b: (i32, i32),
        budget_left: u32,
        costs: &[u32],
    ) -> usize {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        let s = STAMP_SPACING;
        let mut pts = Vec::new();
        let mut row = 0;
        let mut x = x0;
        while x <= x1 {
            let mut y = y0 + if row % 2 == 1 { s / 2 } else { 0 };
            while y <= y1 {
                pts.push((x, y));
                y += s;
            }
            x += s;
            row += 1;
        }
        self.push_undo();
        let n = self.place_all(kind, &pts, budget_left, costs);
        if n == 0 {
            self.undo.pop();
        }
        n
    }

    /// Mirror the selection (all units when `None`) about its own centre.
    pub fn mirror(&mut self, axis: Axis, sel: Option<&[usize]>) {
        let idx = self.indices(sel);
        if idx.is_empty() {
            return;
        }
        self.push_undo();
        let (lo, hi) = match axis {
            Axis::Horizontal => bounds(&self.army, &idx, |u| u.x),
            Axis::Vertical => bounds(&self.army, &idx, |u| u.y),
        };
        for &i in &idx {
            let u = &mut self.army.units[i];
            match axis {
                Axis::Horizontal => u.x = lo + hi - u.x,
                Axis::Vertical => u.y = lo + hi - u.y,
            }
        }
    }

    /// Rotate the selection about its centroid by `degrees`. Units that would leave the field are clamped in.
    pub fn rotate(&mut self, degrees: f32, sel: Option<&[usize]>) {
        let idx = self.indices(sel);
        if idx.is_empty() {
            return;
        }
        self.push_undo();
        let n = idx.len() as f32;
        let cx = idx
            .iter()
            .map(|&i| self.army.units[i].x as f32)
            .sum::<f32>()
            / n;
        let cy = idx
            .iter()
            .map(|&i| self.army.units[i].y as f32)
            .sum::<f32>()
            / n;
        let (s, c) = degrees.to_radians().sin_cos();
        for &i in &idx {
            let u = &mut self.army.units[i];
            let (dx, dy) = (u.x as f32 - cx, u.y as f32 - cy);
            u.x = ((cx + dx * c - dy * s).round() as i32).clamp(FIELD_MIN.0, FIELD_MAX.0);
            u.y = ((cy + dx * s + dy * c).round() as i32).clamp(FIELD_MIN.1, FIELD_MAX.1);
        }
    }

    /// Delete units inside the rectangle (eraser).
    pub fn erase_rect(&mut self, a: (i32, i32), b: (i32, i32)) -> usize {
        let (x0, x1, y0, y1) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
        let before = self.army.units.clone();
        self.army
            .units
            .retain(|u| !(u.x >= x0 && u.x <= x1 && u.y >= y0 && u.y <= y1));
        let removed = before.len() - self.army.units.len();
        if removed > 0 {
            self.commit_before(before);
        }
        removed
    }

    pub fn clear(&mut self) {
        if !self.army.units.is_empty() {
            self.push_undo();
            self.army.units.clear();
        }
    }

    /// Replace the whole army (loading a template).
    pub fn load(&mut self, army: Army) {
        self.push_undo();
        self.army = army;
    }

    fn indices(&self, sel: Option<&[usize]>) -> Vec<usize> {
        match sel {
            Some(s) => s
                .iter()
                .copied()
                .filter(|&i| i < self.army.units.len())
                .collect(),
            None => (0..self.army.units.len()).collect(),
        }
    }
}

fn bounds(a: &Army, idx: &[usize], f: impl Fn(&Placement) -> i32) -> (i32, i32) {
    let v = idx.iter().map(|&i| f(&a.units[i]));
    (v.clone().min().unwrap(), v.max().unwrap())
}

// ---------------------------------------------------------------- template codes

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn b32_encode(data: &[u8]) -> String {
    let (mut out, mut buf, mut bits) = (String::new(), 0u32, 0);
    for &b in data {
        buf = (buf << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((buf >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((buf << (5 - bits)) & 31) as usize] as char);
    }
    out
}

fn b32_decode(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut buf, mut bits) = (Vec::new(), 0u32, 0);
    for c in s.chars() {
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        let v = ALPHABET.iter().position(|&a| a as char == c)? as u32;
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

/// Template code: `SF1-XXXX-XXXX-...` (version, units, CRC-16), safe to paste into chat.
pub fn encode_template(a: &Army) -> String {
    let mut bytes = vec![1u8];
    bytes.extend_from_slice(&(a.units.len() as u16).to_le_bytes());
    for u in &a.units {
        bytes.push(u.kind);
        bytes.extend_from_slice(&(u.x as u16).to_le_bytes());
        bytes.extend_from_slice(&(u.y as u16).to_le_bytes());
    }
    let crc = crc16(&bytes);
    bytes.extend_from_slice(&crc.to_le_bytes());
    let body = b32_encode(&bytes);
    let groups: Vec<&str> = body
        .as_bytes()
        .chunks(5)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect();
    format!("SF1-{}", groups.join("-"))
}

#[derive(Debug, PartialEq, Eq)]
pub enum TemplateError {
    Prefix,
    Encoding,
    Truncated,
    Checksum,
    Version,
    OutOfField,
}

pub fn decode_template(code: &str) -> Result<Army, TemplateError> {
    let code = code.trim();
    let rest = match code.get(..4) {
        Some(p) if p.eq_ignore_ascii_case("SF1-") => &code[4..],
        _ => return Err(TemplateError::Prefix),
    };
    let flat: String = rest
        .chars()
        .filter(|c| *c != '-' && !c.is_whitespace())
        .collect();
    let bytes = b32_decode(&flat).ok_or(TemplateError::Encoding)?;
    if bytes.len() < 5 {
        return Err(TemplateError::Truncated);
    }
    let n = u16::from_le_bytes([bytes[1], bytes[2]]) as usize;
    let need = 3 + n * 5 + 2;
    if bytes.len() < need {
        return Err(TemplateError::Truncated);
    }
    let crc = u16::from_le_bytes([bytes[need - 2], bytes[need - 1]]);
    if crc != crc16(&bytes[..need - 2]) {
        return Err(TemplateError::Checksum);
    }
    if bytes[0] != 1 {
        return Err(TemplateError::Version);
    }
    let mut army = Army::default();
    for i in 0..n {
        let o = 3 + i * 5;
        let (x, y) = (
            u16::from_le_bytes([bytes[o + 1], bytes[o + 2]]) as i32,
            u16::from_le_bytes([bytes[o + 3], bytes[o + 4]]) as i32,
        );
        if !in_field(x, y) {
            return Err(TemplateError::OutOfField);
        }
        army.units.push(Placement {
            kind: bytes[o],
            x,
            y,
        });
    }
    Ok(army)
}

#[cfg(test)]
mod tests {
    use super::*;
    const COSTS: [u32; 4] = [10, 25, 18, 20];

    #[test]
    fn stamps_have_expected_counts() {
        assert_eq!(stamp_positions(Stamp::Line(7), 100, 200).len(), 7);
        assert_eq!(stamp_positions(Stamp::Block(4, 5), 100, 200).len(), 20);
        assert_eq!(
            stamp_positions(Stamp::Wedge(4), 100, 200).len(),
            4 + 3 + 2 + 1
        );
        assert!(stamp_positions(Stamp::Ring(30), 100, 200).len() >= 20);
    }

    #[test]
    fn stamp_places_and_budget_caps() {
        let mut e = Editor::default();
        let n = e.apply_stamp(0, Stamp::Block(5, 5), 200, 300, 100, &COSTS);
        assert_eq!(n, 10); // 100 / 10
        assert_eq!(e.army.len(), 10);
    }

    #[test]
    fn unlimited_undo_redo() {
        let mut e = Editor::default();
        for i in 0..200 {
            e.apply_stamp(
                0,
                Stamp::Line(1),
                20 + (i % 40) * 10,
                20 + (i / 40) * 10,
                100_000,
                &COSTS,
            );
        }
        assert_eq!(e.army.len(), 200);
        assert_eq!(e.undo_depth(), 200);
        for _ in 0..200 {
            assert!(e.undo());
        }
        assert!(e.army.is_empty() && !e.undo());
        for _ in 0..200 {
            assert!(e.redo());
        }
        assert_eq!(e.army.len(), 200);
        e.undo();
        e.apply_stamp(1, Stamp::Line(1), 400, 400, 1000, &COSTS);
        assert!(!e.can_redo(), "new edit clears redo");
    }

    #[test]
    fn mirror_is_involution_and_rotate_360_is_identity() {
        let mut e = Editor::default();
        e.apply_stamp(0, Stamp::Wedge(4), 200, 300, 10_000, &COSTS);
        let orig = e.army.units.clone();
        e.mirror(Axis::Vertical, None);
        assert_ne!(e.army.units, orig);
        e.mirror(Axis::Vertical, None);
        assert_eq!(e.army.units, orig);
        e.rotate(90.0, None);
        e.rotate(270.0, None);
        let drift: i32 = e
            .army
            .units
            .iter()
            .zip(&orig)
            .map(|(a, b)| (a.x - b.x).abs() + (a.y - b.y).abs())
            .max()
            .unwrap();
        assert!(drift <= 2, "drift {drift}");
    }

    #[test]
    fn mirror_selection_only() {
        let mut e = Editor::default();
        e.apply_stamp(0, Stamp::Line(3), 100, 100, 1000, &COSTS);
        e.apply_stamp(1, Stamp::Line(1), 150, 100, 1000, &COSTS);
        let last = e.army.units[3];
        e.mirror(Axis::Horizontal, Some(&[0, 1, 2]));
        assert_eq!(e.army.units[3], last);
    }

    #[test]
    fn fill_and_erase() {
        let mut e = Editor::default();
        let n = e.fill_rect(0, (50, 50), (110, 110), 100_000, &COSTS);
        assert!(n >= 80, "{n}");
        let removed = e.erase_rect((0, 0), (80, 200));
        assert!(removed > 0 && e.army.len() == n - removed);
        assert!(e.undo());
        assert_eq!(e.army.len(), n);
    }

    #[test]
    fn measure_works() {
        let m = measure((0, 0), (60, 80));
        assert_eq!(m.distance, 100.0);
        assert_eq!(m.units_across, 100 / STAMP_SPACING as u32 + 1);
        let mut e = Editor::default();
        e.apply_stamp(0, Stamp::Block(3, 4), 100, 100, 1000, &COSTS);
        assert_eq!(
            army_extent(&e.army),
            Some((2 * STAMP_SPACING, 3 * STAMP_SPACING))
        );
    }

    #[test]
    fn template_roundtrip_and_validation() {
        let mut e = Editor::default();
        e.apply_stamp(0, Stamp::Wedge(5), 200, 300, 10_000, &COSTS);
        e.apply_stamp(3, Stamp::Line(6), 100, 300, 10_000, &COSTS);
        let code = encode_template(&e.army);
        assert!(code.starts_with("SF1-"));
        assert_eq!(decode_template(&code).unwrap(), e.army);
        // Forgiving about case, spaces and confusable letters.
        assert_eq!(decode_template(&code.to_lowercase()).unwrap(), e.army);
        // Corrupt one character -> checksum error.
        let mut bad = code.clone().into_bytes();
        let i = bad.len() - 8;
        bad[i] = if bad[i] == b'0' { b'1' } else { b'0' };
        assert!(decode_template(std::str::from_utf8(&bad).unwrap()).is_err());
        assert_eq!(decode_template("nope"), Err(TemplateError::Prefix));
        assert_eq!(decode_template("SF1-"), Err(TemplateError::Truncated));
    }
}
