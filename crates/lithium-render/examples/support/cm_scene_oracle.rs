//! The independent scene reference: an exact 1 cm walk over a membership
//! function, compared with `TreeSnapshot::raycast` ray by ray. The
//! including crate supplies `Result`, `SCENE`, `cm_walk` and `cm_segment`
//! at its root.

use super::cm_segment::Segment;
use super::cm_walk::{Limit, Q, Step, Walk};
use super::{Result, SCENE};
use lithium_core::cm_tree::{ExportWindow, Query, TreeSnapshot};

/// Probe allowance for CPU traces; every scene ray completes within it.
pub(super) const WORK: usize = 1 << 16;

/// The first non-air cell of the exact 1 cm walk, with its entry
/// parameter and normals. `material` takes window-local cells.
pub(super) fn reference(segment: Segment, material: &impl Fn([i64; 3]) -> u8) -> Option<Step> {
    Walk::new(segment.start, segment.delta, Q, Limit::SEGMENT).find(|step| material(step.cell) != 0)
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-12 * expected.abs()
}

/// Per-material and per-entry-face hit counts for one anchor.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Tally {
    pub misses: usize,
    /// Hits by material ID.
    pub materials: [usize; 256],
    /// Hits entering through one face on X, Y or Z, then two and three
    /// tied faces.
    pub faces: [usize; 5],
}

impl Default for Tally {
    fn default() -> Self {
        Self {
            misses: 0,
            materials: [0; 256],
            faces: [0; 5],
        }
    }
}

impl Tally {
    /// Hits on any of `ids`.
    pub fn count(&self, ids: &[u8]) -> usize {
        ids.iter().map(|&id| self.materials[usize::from(id)]).sum()
    }

    /// `misses=…`, then each named material group's hits, then the
    /// entry-face classes.
    pub fn summary(&self, groups: &[(&str, &[u8])]) -> String {
        let mut text = format!("misses={}", self.misses);
        for (name, ids) in groups {
            text += &format!(" {name}={}", self.count(ids));
        }
        let [x, y, z, two, three] = self.faces;
        text + &format!(" faces x={x} y={y} z={z} two={two} three={three}")
    }
}

/// Require the tree trace of every segment to equal the brute-force walk.
pub(super) fn check(
    window: ExportWindow,
    snapshot: &TreeSnapshot,
    segments: &[Segment],
    material: &impl Fn([i64; 3]) -> u8,
) -> Result<Tally> {
    let mut tally = Tally::default();
    for &segment in segments {
        let ray = segment.exact(window)?;
        let hit = match snapshot.raycast(&ray, WORK) {
            Query::Ready(hit) => hit,
            other => {
                return Err(format!("{SCENE} trace incomplete {segment:?}: {other:?}").into());
            }
        };
        match (reference(segment, material), hit) {
            (None, None) => tally.misses += 1,
            (Some(step), Some(hit)) => {
                if step.time.num == 0 {
                    return Err(format!("{SCENE} eye inside geometry {segment:?}").into());
                }
                let id = material(step.cell);
                let cell: [i64; 3] = std::array::from_fn(|i| window.anchor_cm()[i] + step.cell[i]);
                let time = step.time.num as f64 / step.time.den as f64;
                if hit.cell.cm() != cell
                    || hit.material != id
                    || hit.revision != snapshot.revision()
                    || hit.faces.map(|f| f.normals()) != Some(step.normals)
                    || !close(hit.t_m, segment.length_m() * time)
                {
                    return Err(format!("{SCENE} mismatch {segment:?}: {step:?} vs {hit:?}").into());
                }
                tally.materials[usize::from(id)] += 1;
                let tied = step.normals.iter().filter(|n| **n != 0).count();
                let class = match tied {
                    1 => step.normals.iter().position(|n| *n != 0).unwrap_or(0),
                    n => n + 1,
                };
                tally.faces[class] += 1;
            }
            mismatch => {
                return Err(format!("{SCENE} hit/miss mismatch {segment:?}: {mismatch:?}").into());
            }
        }
    }
    Ok(tally)
}

/// Flat-walk totals over 1 cm cells, 32 cm tiles and 512 cm roots, each
/// ending at the brute-force hit or before the excluded endpoint.
pub(super) fn flat_walks(segments: &[Segment], material: &impl Fn([i64; 3]) -> u8) -> [u64; 3] {
    let mut totals = [0; 3];
    for &segment in segments {
        let limit = reference(segment, material).map_or(Limit::SEGMENT, |step| Limit {
            time: step.time,
            inclusive: true,
        });
        for (total, edge) in totals.iter_mut().zip([1, 32, 512]) {
            *total += Walk::new(segment.start, segment.delta, edge * Q, limit).count() as u64;
        }
    }
    totals
}
