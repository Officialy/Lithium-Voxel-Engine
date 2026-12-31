//! PERF-005. Retain a fixed set of verified states, then exercise the
//! actual copy-on-write tree and single-root cache for ten minutes.

use super::super::{Building, Checked, EDITS, Scene};
use crate::{EXPORT, Result, cm_timing, same_export};
use std::io::{BufWriter, Write};
use std::time::{Duration, Instant};

const PERIODS: usize = 5;
const PERIOD: Duration = Duration::from_secs(120);
const MAX_CYCLES: usize = 1 << 16;
type Device<'a> = Option<(&'a wgpu::Device, &'a wgpu::Queue)>;

/// Logical live allocations, including the old snapshot and replacement
/// roots while the next publication is staged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Residency {
    live_branches: usize,
    live_leaves: usize,
    indexed_leaves: usize,
    charged_bytes: usize,
    resident_bytes: usize,
    staged_branches: usize,
    staged_bytes: usize,
    dirty_bytes: usize,
}

#[derive(Clone, Copy, Default)]
struct Sample {
    edit_ms: f64,
    memory: Residency,
}

fn cycle(
    building: &mut Building,
    verified: &[Checked],
    samples: &[[i64; 3]],
    device: Device<'_>,
) -> Result<[Sample; 4]> {
    let mut results = [Sample::default(); 4];
    for ((stage, result), reference) in EDITS.into_iter().zip(&mut results).zip(&verified[1..]) {
        // The resident cache pins the previous snapshot until update succeeds.
        let revision = building.world.snapshot().revision();
        let previous_bytes = building.resident.packed_bytes();
        let clock = Instant::now();
        let next = building
            .script
            .apply(&mut building.world, revision, stage)?;
        result.edit_ms = clock.elapsed().as_secs_f64() * 1000.0;
        let staged_branches = building.world.live_branches();
        let snapshot = building.world.snapshot();
        let changes = building.resident.update(&snapshot, device, samples, &|p| {
            stage.material(&Scene::Full, p)
        })?;
        let dirty_bytes: usize = changes.iter().map(|(_, bytes)| bytes).sum();
        let resident_bytes = building.resident.packed_bytes();
        if next != revision + 1
            || snapshot.revision() != next
            || changes != reference.changes
            || resident_bytes != reference.resident_bytes
            || !same_export(
                &reference.export,
                &snapshot.export_compact(building.window, EXPORT)?,
            )
        {
            return Err(format!("B06 churn diverged at {stage:?} revision {next}").into());
        }
        let leaves = building.world.leaf_stats();
        result.memory = Residency {
            live_branches: building.world.live_branches(),
            live_leaves: leaves.live_entries,
            indexed_leaves: leaves.indexed_entries,
            charged_bytes: leaves.charged_payload,
            resident_bytes,
            staged_branches,
            staged_bytes: previous_bytes + dirty_bytes,
            dirty_bytes,
        };
    }
    Ok(results)
}

/// Stream raw edit samples to stdout. A period always ends at a restored
/// building. Time controls the amount of work, never the edits themselves.
pub(in crate::destructible) fn run(
    building: &mut Building,
    verified: &[Checked],
    samples: &[[i64; 3]],
    device: Device<'_>,
) -> Result<()> {
    if verified.len() != EDITS.len() + 1 {
        return Err("B06 churn needs all five verified states".into());
    }
    let stable = cycle(building, verified, samples, device)?.map(|s| s.memory);
    for (stage, memory) in EDITS.into_iter().zip(stable) {
        eprintln!("B06 churn {} {memory:?}", stage.name(&Scene::Full));
    }
    let mut out = BufWriter::new(std::io::stdout().lock());
    writeln!(
        out,
        "period,cycle,stage,cycle_end_s,edit_ms,resident_bytes,staged_bytes,dirty_bytes,live_branches,staged_branches,live_leaves,indexed_leaves,charged_bytes"
    )?;
    let start = Instant::now();
    let mut cycles = 0_u64;
    for period in 1..=PERIODS {
        let mut times = EDITS.map(|_| Vec::with_capacity(MAX_CYCLES));
        let begin = Instant::now();
        while begin.elapsed() < PERIOD {
            if times[0].len() >= MAX_CYCLES {
                return Err("B06 churn timing sample budget exhausted".into());
            }
            let results = cycle(building, verified, samples, device)?;
            cycles += 1;
            let elapsed = start.elapsed().as_secs_f64();
            for (i, sample) in results.into_iter().enumerate() {
                let name = EDITS[i].name(&Scene::Full);
                let m = sample.memory;
                if m != stable[i] {
                    return Err(format!(
                        "B06 churn residency changed at {name}: {m:?} vs {:?}",
                        stable[i]
                    )
                    .into());
                }
                times[i].push(sample.edit_ms);
                writeln!(
                    out,
                    "{period},{cycles},{name},{elapsed:.6},{:.9},{},{},{},{},{},{},{},{}",
                    sample.edit_ms,
                    m.resident_bytes,
                    m.staged_bytes,
                    m.dirty_bytes,
                    m.live_branches,
                    m.staged_branches,
                    m.live_leaves,
                    m.indexed_leaves,
                    m.charged_bytes
                )?;
            }
        }
        out.flush()?;
        for (stage, values) in EDITS.into_iter().zip(times) {
            let count = values.len();
            let stats = cm_timing::summary(values)?;
            eprintln!(
                "B06 churn period={period} {} samples={count} edit_ms p50={:.6} p99={:.6}",
                stage.name(&Scene::Full),
                stats.median,
                stats.p99
            );
        }
    }
    eprintln!(
        "B06 churn complete elapsed_s={:.3} cycles={cycles} edits={} stable_residency=true",
        start.elapsed().as_secs_f64(),
        4 * cycles
    );
    Ok(())
}

#[test]
fn full_edits_split_and_rejoin_at_both_anchors_and_repeat_without_growth() -> Result<()> {
    use super::{NEAR, REGIONS, Stage, probes};
    use lithium_core::cm_tree::TreeError;
    let rays = probes::segments();
    let points = probes::samples();
    assert_eq!((rays.len(), points.len()), (5844, 63898));
    for window in crate::windows(REGIONS, NEAR)? {
        let mut building = Building::new(window, &Scene::Full)?;
        let mut verified = Vec::new();
        let initial = building.world.snapshot();
        for (stage, misses) in std::iter::once(Stage::Initial)
            .chain(EDITS)
            .zip([544, 546, 2272, 546, 544])
        {
            let checked = building.check(stage, &Scene::Full, &rays, &points, None)?;
            assert_eq!(checked.tally.misses, misses, "{stage:?}");
            if stage == Stage::Cut {
                assert_eq!(checked.components, [78_931_952, 78_931_968]);
            }
            verified.push(checked);
        }
        assert_eq!(verified[0].components, [170_663_936]);
        assert!(same_export(
            &verified[4].export,
            &initial.export_compact(window, EXPORT)?
        ));
        assert!(same_export(&verified[1].export, &verified[3].export));
        assert_eq!(
            building
                .script
                .apply(&mut building.world, initial.revision(), Stage::Drill),
            Err(TreeError::Conflict)
        );
        let first = cycle(&mut building, &verified, &points, None)?.map(|s| s.memory);
        let second = cycle(&mut building, &verified, &points, None)?.map(|s| s.memory);
        assert_eq!(first, second);
        assert_eq!(
            building.world.snapshot().revision(),
            initial.revision() + 12
        );
        // A stale expected residency must stop the next cycle.
        verified[1].resident_bytes += 1;
        assert!(cycle(&mut building, &verified, &points, None).is_err());
    }
    Ok(())
}
