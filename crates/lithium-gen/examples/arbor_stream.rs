//! Exercise player-first region scheduling, warm hits and exact full-bake parity.
//! The reference bake is only for this offline check.
use lithium_core::{
    centimetres::{RegionKey, WorldVoxel},
    cm_store::RegistryKey,
    cm_tree::{ExportLimits, REGION_GENERATION_WORK, TreeLimits},
};
use lithium_gen::arbor::{
    BakeLimits, GenerationLimits, RegionCache, TreeCatalogue, VoxelSampler, generate,
};
use std::{sync::atomic::AtomicBool, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let catalogue = TreeCatalogue::from_toml(include_str!(
        "../../lithium-content/pack/arbor-specimens.toml"
    ))?;
    let name = std::env::args().nth(1).ok_or("specimen required")?;
    let recipe = catalogue
        .specimens
        .iter()
        .find(|r| r.name == name)
        .ok_or("unknown tree")?;
    let tree = generate(recipe, GenerationLimits::default())?;
    let sampler = VoxelSampler::new(&tree)?.with_bark_relief();
    let base = WorldVoxel::new([
        0,
        1 - (f64::from(sampler.bounds().0.y) * 100.).floor() as i64,
        0,
    ])?;
    let limits = BakeLimits {
        storage: TreeLimits {
            leaf_bytes: 192 << 20,
            leaf_entries: 2_000_000,
            branches: 200_000,
            regions: 512,
            edits: 0,
        },
        region_work: 512 * REGION_GENERATION_WORK,
        sample_work: 4_200_000_000,
    };
    let cap = ExportLimits {
        roots: 1,
        branches: 200_000,
        child_refs: 4_000_000,
        leaves: 2_000_000,
        leaf_bytes: 192 << 20,
    };
    let registry = RegistryKey([0xa4; 32]);
    let map = [1, 2, 3, 4];
    let full = sampler.bake_cm(base, registry, map, limits)?;
    let mut cache = RegionCache::new(&sampler, base, registry, map, limits, 4)?;
    let origin = full.window().anchor_cm().map(|v| v.div_euclid(512));
    let [nx, ny, nz] = full.window().regions().map(i64::from);
    let mut keys = vec![];
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                keys.push(RegionKey::new([
                    origin[0] + x,
                    origin[1] + y,
                    origin[2] + z,
                ])?);
            }
        }
    }
    let eye = base.checked_offset([124, 164, 257])?.cm();
    keys.sort_by_key(|k| {
        k.components()
            .iter()
            .zip(eye)
            .map(|(v, e)| (v * 512 + 256 - e).pow(2))
            .sum::<i64>()
    });
    let cancel = AtomicBool::new(false);
    let (mut cold, mut warm, mut total, mut peak) = (0, 0, 0, 0);
    for batch in keys.chunks(4) {
        let begin = Instant::now();
        if cache.prefetch(batch, &cancel)? != batch.len() {
            return Err("unexpected hit".into());
        }
        cold += begin.elapsed().as_micros();
        let mut payload = 0;
        for &key in batch {
            let start = Instant::now();
            let (entry, hit) = cache.get(key, &cancel)?;
            warm += start.elapsed().as_nanos();
            let streamed = entry.export(cap)?;
            let expected = full.snapshot().export_shared(entry.window(), cap)?;
            if !hit
                || streamed.roots() != expected.roots()
                || streamed.branches() != expected.branches()
                || streamed.children() != expected.children()
                || streamed.leaves() != expected.leaves()
            {
                return Err(format!("region mismatch at {key:?}").into());
            }
            payload += streamed
                .leaves()
                .iter()
                .map(|l| l.encoded_len())
                .sum::<usize>();
            total += entry.occupied;
        }
        peak = peak.max(payload);
    }
    if total != full.occupied {
        return Err("occupancy differs".into());
    }
    println!(
        "{name} regions={} cells={total} cold_total_us={cold} warm_total_ns={warm} max_batch_leaf_bytes={peak}",
        keys.len()
    );
    Ok(())
}
