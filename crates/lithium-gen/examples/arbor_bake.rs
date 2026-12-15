//! Export one whole procedural tree through the experimental cm world.
//! Usage: arbor_bake SPECIMEN NEW_FILE [--verify] [--catalogue FILE] [--plot FILE | --woodland MASTER_SEED] [--cuts FILE] from the repository root.

use lithium_core::centimetres::WorldVoxel;
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{
    CellBox, ExportLimits, ExportRef, Query, REGION_GENERATION_WORK, SnapshotExport, TreeLimits,
};
use lithium_gen::arbor::{
    ARBOR_VERSION, BakeLimits, BranchCuts, GenerationLimits, Planting, TreeCatalogue,
    VOXELIZER_VERSION, VoxelSampler, Woodland, generate, grow_in_stand,
};
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const ROOTS: usize = 512;
const LEAVES: usize = 2_000_000;
const BYTES: usize = 192 * 1024 * 1024;
const BRANCHES: usize = 200_000;

// Standalone registry only. These IDs must be rebound for a live game.
const REGISTRY: RegistryKey = RegistryKey([0xa4; 32]);

fn reference(out: &mut impl Write, r: ExportRef) -> Result<()> {
    let (tag, index) = match r {
        ExportRef::Unknown => return Err("incomplete tree window".into()),
        ExportRef::Uniform(m) => (0, u32::from(m)),
        ExportRef::Branch(i) => (1, i),
        ExportRef::Leaf(i) => (2, i),
    };
    out.write_all(&[tag])?;
    out.write_all(&index.to_le_bytes())?;
    Ok(())
}

// Diagnostic container only. Preserve packed exception masks and the engine's
// shared canonical leaf bytes. A missing final marker means incomplete output.
fn write_tree(out: &mut impl Write, e: &SnapshotExport, hash: u64, base: WorldVoxel) -> Result<()> {
    out.write_all(b"LTARB04\0")?;
    for n in [ARBOR_VERSION, VOXELIZER_VERSION] {
        out.write_all(&n.to_le_bytes())?;
    }
    out.write_all(&hash.to_le_bytes())?;
    out.write_all(&e.registry().0)?;
    for n in base.cm().into_iter().chain(e.window().anchor_cm()) {
        out.write_all(&n.to_le_bytes())?;
    }
    for n in e.window().regions() {
        out.write_all(&n.to_le_bytes())?;
    }
    for n in [
        e.roots().len(),
        e.branches().len(),
        e.children().len(),
        e.leaves().len(),
    ] {
        out.write_all(&u32::try_from(n)?.to_le_bytes())?;
    }
    for &r in e.roots() {
        reference(out, r)?;
    }
    for b in e.branches() {
        out.write_all(&[b.default_material])?;
        out.write_all(&b.mask.to_le_bytes())?;
        out.write_all(&b.first_child.to_le_bytes())?;
    }
    for &r in e.children() {
        reference(out, r)?;
    }
    for leaf in e.leaves() {
        out.write_all(&u16::try_from(leaf.encoded_len())?.to_le_bytes())?;
        out.write_all(leaf.as_bytes())?;
    }
    out.write_all(b"COMPLETE")?;
    out.flush()?;
    Ok(())
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Plot {
    site: Vec<Site>,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Site {
    name: String,
    base_cm: [i64; 3],
}

fn read(path: Option<String>) -> Result<String> {
    let mut text = String::new();
    File::open(path.ok_or("expected input path")?)?
        .take((16 << 20) + 1)
        .read_to_string(&mut text)?;
    if text.len() > 16 << 20 {
        return Err("input exceeds 16 MiB".into());
    }
    Ok(text)
}

fn in_plot(
    text: &str,
    recipes: &TreeCatalogue,
    name: &str,
) -> Result<lithium_gen::arbor::TreeAsset> {
    let plot: Plot = toml::from_str(text)?;
    if plot.site.len() > 256 {
        return Err("plot exceeds 256 sites".into());
    }
    let mut target = None;
    let mut sites = Vec::new();
    for s in plot.site {
        let recipe = recipes
            .specimens
            .iter()
            .find(|r| r.name == s.name)
            .ok_or("unknown planting")?
            .clone();
        if recipe.name == name && target.replace(sites.len()).is_some() {
            return Err("ambiguous subject in plot".into());
        }
        sites.push(Planting {
            base: WorldVoxel::new(s.base_cm)?,
            recipe,
        });
    }
    Ok(grow_in_stand(
        &sites,
        target.ok_or("subject absent from plot")?,
        GenerationLimits::default(),
    )?)
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let name = args.next().ok_or("expected specimen name")?;
    let path = args.next().ok_or("expected new output path")?;
    let mut verify = false;
    let mut source = None;
    let mut plot = None;
    let mut woodland = None;
    let mut cuts = None;
    while let Some(option) = args.next() {
        match option.as_str() {
            "--verify" if !verify => verify = true,
            "--catalogue" if source.is_none() => source = Some(read(args.next())?),
            "--woodland" if woodland.is_none() && plot.is_none() => {
                woodland = Some(args.next().ok_or("missing master seed")?.parse::<u64>()?)
            }
            "--plot" if plot.is_none() && woodland.is_none() => plot = Some(read(args.next())?),
            "--cuts" if cuts.is_none() => cuts = Some(read(args.next())?),
            _ => return Err("unknown or repeated option".into()),
        }
    }
    let recipes = TreeCatalogue::from_toml(source.as_deref().unwrap_or(include_str!(
        "../../lithium-content/pack/arbor-specimens.toml"
    )))?;
    let mut tree = if let Some(seed) = woodland {
        let field = Woodland::new(&recipes, seed)?;
        let site = if let Some((x, z)) = name.split_once(',') {
            let (x, z) = (x.parse::<i64>()?, z.parse::<i64>()?);
            let hi = [
                x.checked_add(1).ok_or("X overflow")?,
                z.checked_add(1).ok_or("Z overflow")?,
            ];
            field
                .sites([x, z], hi)?
                .pop()
                .ok_or("no planting at coordinates")?
        } else {
            field
                .sites([-6400; 2], [6400; 2])?
                .get(name.parse::<usize>()?)
                .ok_or("woodland tree ID outside plot")?
                .clone()
        };
        println!(
            "woodland_seed={seed} subject={} position_cm={:?}",
            site.recipe.name,
            site.base.cm()
        );
        field.grow(&site, GenerationLimits::default())?
    } else if let Some(text) = plot {
        in_plot(&text, &recipes, &name)?
    } else {
        let recipe = recipes
            .specimens
            .iter()
            .find(|r| r.name == name)
            .ok_or("unknown specimen")?;
        generate(recipe, GenerationLimits::default())?
    };
    if let Some(text) = cuts {
        tree = toml::from_str::<BranchCuts>(&text)?.replay(&tree)?;
    }
    let sampler = VoxelSampler::new(&tree)?.with_bark_relief();
    // Keep the trunk on signed X/Z seams. Raise the base enough to include the flare.
    let (lo, hi) = sampler.bounds();
    let low = lo
        .to_array()
        .map(|v| (f64::from(v) * 100.).floor() as i64 - 1);
    let high = hi
        .to_array()
        .map(|v| (f64::from(v) * 100.).ceil() as i64 + 1);
    let base = WorldVoxel::new([0, -low[1], 0])?;
    let limits = BakeLimits {
        storage: TreeLimits {
            leaf_bytes: BYTES,
            leaf_entries: LEAVES,
            branches: BRANCHES,
            regions: ROOTS,
            edits: 0,
        },
        region_work: ROOTS * REGION_GENERATION_WORK,
        sample_work: 4_200_000_000,
    };
    let time = Instant::now();
    let baked = sampler.bake_cm(base, REGISTRY, [1, 2, 3, 4], limits)?;
    let elapsed = time.elapsed();
    let window = baked.window();
    let min = window.anchor_cm();
    let end = std::array::from_fn(|i| min[i] + i64::from(window.extent_cm()[i]));
    let count = baked
        .snapshot()
        .present_count(CellBox::new(min, end)?, limits.region_work + ROOTS);
    if count != Query::Ready(u128::from(baked.occupied)) {
        return Err("snapshot occupancy mismatch".into());
    }
    let time = Instant::now();
    let export = baked.export(ExportLimits {
        roots: ROOTS,
        branches: BRANCHES,
        child_refs: 4_000_000,
        leaves: LEAVES,
        leaf_bytes: BYTES,
    })?;
    println!(
        "{name} hash={:016x} base={:?} regions={:?} occupied={} blocks={} work={} bake_ms={} export_ms={}",
        tree.stable_hash(),
        base.cm(),
        window.regions(),
        baked.occupied,
        baked.blocks,
        baked.sample_work,
        elapsed.as_millis(),
        time.elapsed().as_millis()
    );
    println!(
        "bounds_cm={low:?}..{high:?} branches={} refs={} unique_leaves={} payload_bytes={}",
        export.branches().len(),
        export.children().len(),
        export.leaves().len(),
        export
            .leaves()
            .iter()
            .map(|l| l.encoded_len())
            .sum::<usize>()
    );
    if verify {
        let mut seen = 0;
        let mut checked = 0u64;
        for z in low[2]..high[2] {
            for y in low[1]..high[1] {
                for x in low[0]..high[0] {
                    let p = [x, y, z];
                    let class = sampler.sample_cm(p);
                    checked += 1;
                    if class != 0 {
                        if baked.snapshot().voxel(base.checked_offset(p)?) != Query::Ready(class) {
                            return Err(format!("class mismatch at {p:?}").into());
                        }
                        seen += 1;
                    }
                }
            }
        }
        // The matching total rules out any extra occupied cells, including padding.
        if seen != baked.occupied {
            return Err("extra snapshot cells".into());
        }
        println!("verified_cells={checked} matching_non_air={seen}");
    }
    let file = File::create_new(&path)?;
    write_tree(
        &mut BufWriter::new(&file),
        &export,
        tree.stable_hash(),
        base,
    )?;
    println!("file_bytes={}", file.metadata()?.len());
    Ok(())
}
