//! B05 CPU Vulkan correctness capture and explicit, separate trace benchmark.

mod bench;
#[path = "../support/cm_capture.rs"]
mod cm_capture;
#[path = "../support/cm_compare.rs"]
mod cm_compare;
#[path = "../support/cm_discrete.rs"]
mod cm_discrete;
#[path = "../support/cm_software.rs"]
mod cm_software;
mod fixture;
mod rays;
mod resident;
mod seams;

use cm_software::Result;
use fixture::{SLAB_DEPTH, SLABS, Scene};
use lithium_core::cm_tree::{Query, TreeSnapshot};
use lithium_render::cm_gpu::{
    CmGpuError, CmHit, CmRayQ12, CmStatus, Q12_TICKS_PER_CM, Q12Traversal, SnapshotGpu,
};

fn check_exact(full: &TreeSnapshot, input: CmRayQ12, hit: CmHit) -> Result<()> {
    let window = fixture::window()?;
    let exact = input.to_exact(window)?;
    cm_compare::compare(full, window, input, &exact, hit)?;
    let probes = hit.probes as usize;
    if probes == 0
        || !matches!(full.raycast(&exact, probes), Query::Ready(_))
        || !matches!(full.raycast(&exact, probes - 1), Query::BudgetExceeded)
    {
        return Err(format!("incorrect probe count for {input:?}: {hit:?}").into());
    }
    Ok(())
}

#[derive(Default)]
struct Capture {
    interior_hits: usize,
    exterior_hits: usize,
    misses: usize,
    max_probes: u32,
    checksum: u64,
}

impl Capture {
    fn check(
        &mut self,
        full: &TreeSnapshot,
        layer: u32,
        packets: &[CmRayQ12],
        hits: &[CmHit],
    ) -> Result<()> {
        if packets.len() != rays::COUNT || hits.len() != packets.len() {
            return Err("incomplete B05 query batch".into());
        }
        for (&input, &hit) in packets.iter().zip(hits) {
            check_exact(full, input, hit)?;
            // The unused part of a slab upload must be unobservable even on
            // a miss. Linear segments stay within the bounds of their ends.
            let scale = Q12_TICKS_PER_CM as i32;
            let depth = SLAB_DEPTH as i32 * scale;
            let start = input.cell[2] * scale + input.fraction_q12[2] as i32 - layer as i32 * depth;
            let end = start + input.displacement_q12[2];
            if !(0..depth).contains(&start) || !(0..=depth).contains(&end) {
                return Err(format!("ray escapes layer {layer}: {input:?}").into());
            }
            match hit.kind() {
                Some(CmStatus::Hit) if input.cell[0] < 512 => self.exterior_hits += 1,
                Some(CmStatus::Hit) => self.interior_hits += 1,
                Some(CmStatus::Miss) => self.misses += 1,
                _ => return Err(format!("unresolved B05 result: {hit:?}").into()),
            }
            self.max_probes = self.max_probes.max(hit.probes);
            // Fold every ABI word, including the exact fraction and work count.
            for word in bytemuck::cast::<_, [u32; 12]>(hit) {
                self.checksum = (self.checksum ^ u64::from(word)).wrapping_mul(0x100_0000_01b3);
            }
        }
        Ok(())
    }

    fn report(self, scene: Scene) -> Result<()> {
        let count = self.interior_hits + self.exterior_hits + self.misses;
        let expected = match scene {
            Scene::Checker => 0xed74_fd3a_1f2e_0140,
            Scene::Random => 0xbca1_ae4e_6f07_54f6,
            Scene::Sparse => 0x951b_9148_387f_b51c,
            Scene::Slab(_) => return Err("B05 requires a complete capture".into()),
        };
        eprintln!(
            "B05 {scene:?} verified={count} interior_hits={} exterior_hits={} misses={} max_probes={} checksum={:016x}",
            self.interior_hits, self.exterior_hits, self.misses, self.max_probes, self.checksum,
        );
        if count != SLABS as usize * rays::COUNT
            || self.interior_hits == 0
            || self.exterior_hits == 0
            || self.misses == 0
        {
            return Err("incomplete interior, exterior or miss coverage".into());
        }
        if self.checksum != expected {
            return Err(format!("{scene:?} expected V1 hit checksum {expected:016x}").into());
        }
        Ok(())
    }
}

// Exercise both the full query and first failing budget on the same upload.
// These synchronous comparisons stay outside the benchmark.
fn compare_leaf(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    root: &SnapshotGpu,
    cached: &SnapshotGpu,
    inputs: &[CmRayQ12],
    expected: &[CmHit],
) -> Result<()> {
    if cached.trace_q12(device, queue, inputs)? != expected {
        return Err("last-leaf traversal changed B05 hit records".into());
    }
    let mut reduced = inputs.to_vec();
    for (ray, hit) in reduced.iter_mut().zip(expected) {
        ray.work = hit.probes.checked_sub(1).ok_or("missing B05 probe count")?;
    }
    let exhausted = root.trace_q12(device, queue, &reduced)?;
    if exhausted != cached.trace_q12(device, queue, &reduced)?
        || exhausted
            .iter()
            .zip(&reduced)
            .any(|(hit, ray)| hit.kind() != Some(CmStatus::Budget) || hit.probes != ray.work)
    {
        return Err("last-leaf traversal changed B05 exhaustion".into());
    }
    Ok(())
}

fn verify_single(device: &wgpu::Device, queue: &wgpu::Queue, scene: Scene) -> Result<SnapshotGpu> {
    let full = scene.generate()?;
    let upload = SnapshotGpu::new(device, &scene.pack(&full)?)?;
    let cached = upload.with_q12_traversal(device, Q12Traversal::LastLeaf)?;
    let mut capture = Capture::default();
    for layer in 0..SLABS {
        let inputs = rays::packets((layer * SLAB_DEPTH) as i32);
        let hits = upload.trace_q12(device, queue, &inputs)?;
        capture.check(&full, layer, &inputs, &hits)?;
        compare_leaf(device, queue, &upload, &cached, &inputs, &hits)?;
    }
    capture.report(scene)?;
    Ok(upload)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    Default,
    Full,
    IfSupported,
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let binding = match args.as_slice() {
        [] => Binding::Default,
        [arg] if arg == "--full" => Binding::Full,
        [arg] if arg == "--full-if-supported" => Binding::IfSupported,
        [arg, rest @ ..] if arg == "--bench" => return bench::run(rest),
        _ => return Err("usage: cm_b05 [--full | --full-if-supported | --bench ...]".into()),
    };
    let (device, queue) = cm_software::software_device(wgpu::Features::SHADER_INT64)?;
    eprintln!(
        "B05 Q12 trace SHADER_INT64 enabled: {}",
        device.features().contains(wgpu::Features::SHADER_INT64)
    );
    eprintln!(
        "B05 V1 seed={:#010x} query_buffers={} bytes",
        fixture::SEED,
        3 * rays::COUNT * size_of::<CmHit>()
    );
    verify_single(&device, &queue, Scene::Sparse)?;
    let mut upload = verify_single(&device, &queue, Scene::Checker)?;

    // A real complete Raw8 export exceeds the default storage binding.
    // Exercise the uploader's refusal and prove the old GPU buffer survived.
    let full = Scene::Random.generate()?;
    let inputs = rays::packets(0);
    let before = upload.trace_q12(&device, &queue, &inputs)?;
    let packed = Scene::Random.pack(&full)?;
    if size_of_val(packed.words()) as u64 <= device.limits().max_storage_buffer_binding_size
        || !matches!(
            upload.with_snapshot(&device, &packed),
            Err(CmGpuError::DeviceLimit("storage buffer bytes"))
        )
    {
        return Err("expected full B05 Raw8 storage binding refusal".into());
    }
    // Preserve exactly the rejected words only for the second device.
    let resident_pack = (binding != Binding::Default).then_some(packed);
    if upload.trace_q12(&device, &queue, &inputs)? != before {
        return Err("failed upload changed the checkerboard".into());
    }
    eprintln!("B05 full Raw8 binding refused, retained checkerboard identical");

    // Keep the complete CPU reference alive across all four bounded uploads.
    let mut capture = Capture::default();
    let mut reference = Vec::new();
    if resident_pack.is_some() {
        reference.try_reserve_exact(SLABS as usize * rays::COUNT)?;
    }
    for layer in 0..SLABS {
        let scene = Scene::Slab(layer);
        let packed = scene.pack(&scene.generate()?)?;
        upload = upload.with_snapshot(&device, &packed)?;
        drop(packed);
        let inputs = rays::packets((layer * SLAB_DEPTH) as i32);
        let hits = upload.trace_q12(&device, &queue, &inputs)?;
        capture.check(&full, layer, &inputs, &hits)?;
        let cached = upload.with_q12_traversal(&device, Q12Traversal::LastLeaf)?;
        compare_leaf(&device, &queue, &upload, &cached, &inputs, &hits)?;
        if resident_pack.is_some() {
            reference.extend_from_slice(&hits);
        }
    }
    capture.report(Scene::Random)?;
    let count = 3 * SLABS as usize * rays::COUNT;
    eprintln!("B05 root/leaf parity: {count} exact and {count} one-probe-short records");
    if let Some(packed) = resident_pack {
        drop(upload);
        drop(queue);
        drop(device);
        resident::verify(&full, packed, &reference, binding)?;
    }
    Ok(())
}
