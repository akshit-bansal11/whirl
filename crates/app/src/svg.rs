//! The part of SVG path data that the Lucide icons use, turned into absolute segments.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(f32, f32),
    Line(f32, f32),
    Cubic([f32; 6]),
    Arc {
        r: (f32, f32),
        rotation: f32,
        large: bool,
        sweep: bool,
        to: (f32, f32),
    },
    Close,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn skip(&mut self) {
        while let [b' ' | b',' | b'\n' | b'\t', rest @ ..] = self.0 {
            self.0 = rest;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        match self.0 {
            [c, rest @ ..] if c.is_ascii_alphabetic() => {
                self.0 = rest;
                Some(*c)
            }
            _ => None,
        }
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let mut end = usize::from(matches!(self.0.first(), Some(b'-' | b'+')));
        let mut dot = false;
        while let Some(&c) = self.0.get(end) {
            match c {
                b'0'..=b'9' => {}
                b'.' if !dot => dot = true,
                _ => break,
            }
            end += 1;
        }
        let value = std::str::from_utf8(&self.0[..end]).ok()?.parse().ok()?;
        self.0 = &self.0[end..];
        Some(value)
    }

    /// An arc flag is one digit, and may touch the number after it.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first == b'1')
    }
}

/// Reads `d`. Unknown commands end the path.
pub fn parse(d: &str) -> Vec<Segment> {
    let mut reader = Reader(d.as_bytes());
    let mut out = Vec::new();
    let (mut at, mut start) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    // The second control point of the last cubic, for `s`.
    let mut control: Option<(f32, f32)> = None;
    // The control point of the last quadratic curve, for `t`.
    let mut quad: Option<(f32, f32)> = None;
    let mut command = 0u8;
    loop {
        if let Some(next) = reader.command() {
            command = next;
        } else {
            reader.skip();
            if reader.0.is_empty() {
                return out;
            }
            // Numbers after a move are lines.
            command = match command {
                b'M' => b'L',
                b'm' => b'l',
                other => other,
            };
        }
        let base = if command.is_ascii_lowercase() {
            at
        } else {
            (0.0, 0.0)
        };
        let mut bent = None;
        let mut step = |reader: &mut Reader<'_>| -> Option<(Segment, (f32, f32))> {
            let point = |reader: &mut Reader<'_>| {
                Some((base.0 + reader.number()?, base.1 + reader.number()?))
            };
            Some(match command.to_ascii_uppercase() {
                b'M' => {
                    let p = point(reader)?;
                    (Segment::Move(p.0, p.1), p)
                }
                b'L' => {
                    let p = point(reader)?;
                    (Segment::Line(p.0, p.1), p)
                }
                b'H' => {
                    let p = (base.0 + reader.number()?, at.1);
                    (Segment::Line(p.0, p.1), p)
                }
                b'V' => {
                    let p = (at.0, base.1 + reader.number()?);
                    (Segment::Line(p.0, p.1), p)
                }
                c @ (b'C' | b'S') => {
                    let one = if c == b'C' {
                        point(reader)?
                    } else {
                        control.map_or(at, |(x, y)| (2.0 * at.0 - x, 2.0 * at.1 - y))
                    };
                    let two = point(reader)?;
                    let p = point(reader)?;
                    (Segment::Cubic([one.0, one.1, two.0, two.1, p.0, p.1]), p)
                }
                c @ (b'Q' | b'T') => {
                    let by = if c == b'Q' {
                        point(reader)?
                    } else {
                        quad.map_or(at, |(x, y)| (2.0 * at.0 - x, 2.0 * at.1 - y))
                    };
                    let p = point(reader)?;
                    // The same curve as a cubic.
                    let third = |from: f32, to: f32| from + (to - from) * 2.0 / 3.0;
                    bent = Some(by);
                    let cubic = [
                        third(at.0, by.0),
                        third(at.1, by.1),
                        third(p.0, by.0),
                        third(p.1, by.1),
                        p.0,
                        p.1,
                    ];
                    (Segment::Cubic(cubic), p)
                }
                b'A' => {
                    let r = (reader.number()?, reader.number()?);
                    let rotation = reader.number()?;
                    let large = reader.flag()?;
                    let sweep = reader.flag()?;
                    let to = point(reader)?;
                    let arc = Segment::Arc {
                        r,
                        rotation,
                        large,
                        sweep,
                        to,
                    };
                    (arc, to)
                }
                b'Z' => (Segment::Close, start),
                _ => return None,
            })
        };
        let Some((segment, end)) = step(&mut reader) else {
            return out;
        };
        control = match segment {
            Segment::Cubic(c) => Some((c[2], c[3])),
            _ => None,
        };
        quad = bent;
        if matches!(segment, Segment::Move(..)) {
            start = end;
        }
        at = end;
        out.push(segment);
        // `z` takes no numbers, so a number after it would repeat it for ever.
        if segment == Segment::Close {
            command = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::{ICONS, Shape};

    #[test]
    fn reads_relative_and_compact_forms() {
        assert_eq!(
            parse("M4 17 10 11h2v-1z"),
            [
                Segment::Move(4.0, 17.0),
                Segment::Line(10.0, 11.0),
                Segment::Line(12.0, 11.0),
                Segment::Line(12.0, 10.0),
                Segment::Close,
            ]
        );
        assert_eq!(
            parse("M1 1a2 2 0 012-.5.5"),
            [
                Segment::Move(1.0, 1.0),
                Segment::Arc {
                    r: (2.0, 2.0),
                    rotation: 0.0,
                    large: false,
                    sweep: true,
                    to: (3.0, 0.5),
                },
            ]
        );
    }

    #[test]
    fn reads_quadratic_curves_as_cubic_ones() {
        assert_eq!(
            parse("M0 0Q3 3 6 0T12 0"),
            [
                Segment::Move(0.0, 0.0),
                Segment::Cubic([2.0, 2.0, 4.0, 2.0, 6.0, 0.0]),
                Segment::Cubic([8.0, -2.0, 10.0, -2.0, 12.0, 0.0]),
            ]
        );
    }

    #[test]
    fn every_icon_path_is_read_to_its_end() {
        for (name, shapes) in ICONS {
            for shape in *shapes {
                let Shape::Path(d) = shape else { continue };
                let segments = parse(d);
                assert!(
                    matches!(segments.first(), Some(Segment::Move(..))),
                    "{name}"
                );
                for segment in &segments {
                    let end = match segment {
                        Segment::Move(x, y) | Segment::Line(x, y) => (*x, *y),
                        Segment::Cubic(c) => (c[4], c[5]),
                        Segment::Arc { to, .. } => *to,
                        Segment::Close => continue,
                    };
                    // Lucide draws on a 24 x 24 grid: a misread number lands far outside it.
                    assert!(
                        (0.0..=24.0).contains(&end.0) && (0.0..=24.0).contains(&end.1),
                        "{name}: {end:?} in {d}"
                    );
                }
            }
        }
    }
}
