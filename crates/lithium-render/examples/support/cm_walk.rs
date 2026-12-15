//! Exact walks over a cubic grid along finite Q12 segments, with the cell
//! conventions of `TreeSnapshot::raycast`, as an independent reference.
//!
//! A start exactly on a plane belongs to the negative-side cell when the
//! segment travels negatively on that axis. Crossings are ordered by exact
//! rational parameters. Tied crossings advance together, so cells that a
//! segment only touches along an edge or corner are never visited.

use std::cmp::Ordering;

/// Q12 ticks per centimetre, `Q12_TICKS_PER_CM`.
pub const Q: i64 = 4096;

/// An exact segment parameter `num / den` with `den > 0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    pub num: i128,
    pub den: i128,
}

impl Time {
    pub const ZERO: Self = Self { num: 0, den: 1 };
    pub const ONE: Self = Self { num: 1, den: 1 };

    pub fn cmp(self, other: Self) -> Ordering {
        (self.num * other.den).cmp(&(other.num * self.den))
    }
}

/// Where a walk stops: at `time` inclusive for a known entry, or before
/// `Time::ONE` for the excluded endpoint of a half-open segment.
#[derive(Clone, Copy, Debug)]
pub struct Limit {
    pub time: Time,
    pub inclusive: bool,
}

impl Limit {
    pub const SEGMENT: Self = Self {
        time: Time::ONE,
        inclusive: false,
    };

    fn admits(self, time: Time) -> bool {
        match time.cmp(self.time) {
            Ordering::Less => true,
            Ordering::Equal => self.inclusive,
            Ordering::Greater => false,
        }
    }
}

/// One visited cell, the parameter at which the walk entered it and the
/// entry normals: `-sign(delta)` on every axis crossed at that parameter.
/// The start cell has time zero and no normals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub cell: [i64; 3],
    pub time: Time,
    pub normals: [i8; 3],
}

#[derive(Clone, Copy, Debug)]
struct Planes {
    plane: i64,
    step: i64,
    start: i64,
    den: i128,
}

impl Planes {
    fn time(&self) -> Time {
        Time {
            num: i128::from((self.plane - self.start).abs()),
            den: self.den,
        }
    }
}

/// Iterator over the cells of `grid`-tick cubes that a segment visits.
#[derive(Clone, Debug)]
pub struct Walk {
    axes: [Option<Planes>; 3],
    cell: [i64; 3],
    limit: Limit,
    started: bool,
}

impl Walk {
    /// `start` and `delta` are Q12 ticks in a common frame; `grid` is the
    /// positive cube edge in ticks.
    pub fn new(start: [i64; 3], delta: [i32; 3], grid: i64, limit: Limit) -> Self {
        let mut cell = [0; 3];
        let axes = std::array::from_fn(|axis| {
            let s = start[axis];
            let d = delta[axis];
            cell[axis] = s.div_euclid(grid);
            let (plane, step) = match d.cmp(&0) {
                Ordering::Equal => return None,
                Ordering::Greater => ((cell[axis] + 1) * grid, grid),
                Ordering::Less => {
                    if s.rem_euclid(grid) == 0 {
                        cell[axis] -= 1;
                    }
                    (cell[axis] * grid, -grid)
                }
            };
            Some(Planes {
                plane,
                step,
                start: s,
                den: i128::from(d.unsigned_abs()),
            })
        });
        Self {
            axes,
            cell,
            limit,
            started: false,
        }
    }
}

impl Iterator for Walk {
    type Item = Step;

    fn next(&mut self) -> Option<Step> {
        if !self.started {
            self.started = true;
            return Some(Step {
                cell: self.cell,
                time: Time::ZERO,
                normals: [0; 3],
            });
        }
        let time = self
            .axes
            .iter()
            .flatten()
            .map(Planes::time)
            .filter(|&time| self.limit.admits(time))
            .min_by(|a, b| a.cmp(*b))?;
        let mut normals = [0; 3];
        for (axis, planes) in self.axes.iter_mut().enumerate() {
            if let Some(planes) = planes
                && planes.time().cmp(time) == Ordering::Equal
            {
                let sign = planes.step.signum();
                self.cell[axis] += sign;
                normals[axis] = -sign as i8;
                planes.plane += planes.step;
            }
        }
        Some(Step {
            cell: self.cell,
            time,
            normals,
        })
    }
}
