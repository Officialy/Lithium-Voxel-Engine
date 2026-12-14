//! Optional whole-region verification on a second, independently admitted device.

use super::fixture::{SLAB_DEPTH, SLABS, Scene};
use super::{Binding, Capture, Result, check_exact, cm_software, compare_leaf, rays, seams};
use lithium_core::cm_tree::TreeSnapshot;
use lithium_render::cm_gpu::{CmHit, PackedSnapshot, Q12Traversal, SnapshotGpu};

fn required_limits(available: &wgpu::Limits, bytes: u64) -> Result<wgpu::Limits> {
    let requested = wgpu::Limits {
        max_storage_buffer_binding_size: bytes,
        ..Default::default()
    };
    if !requested.check_limits(available) {
        return Err(format!(
            "B05 --full unsupported: need storage binding {bytes} and buffer {} bytes, adapter offers {} and {} respectively. Run without --full for the bounded fixture.",
            requested.max_buffer_size,
            available.max_storage_buffer_binding_size,
            available.max_buffer_size,
        ).into());
    }
    Ok(requested)
}

pub(super) fn verify(
    full: &TreeSnapshot,
    packed: PackedSnapshot,
    reference: &[CmHit],
    binding: Binding,
) -> Result<()> {
    let (layers, remainder) = reference.as_chunks::<{ rays::COUNT }>();
    if layers.len() != SLABS as usize || !remainder.is_empty() {
        return Err("missing B05 layer results".into());
    }
    let adapter = cm_software::software_adapter()?;
    let available = adapter.limits();
    let bytes = u64::try_from(size_of_val(packed.words()))?;
    eprintln!(
        "B05 --full adapter storage binding={} buffer={} requested_binding={bytes} bytes",
        available.max_storage_buffer_binding_size, available.max_buffer_size,
    );
    // Only an advertised limit shortfall can skip the optional CI run.
    // A request, validation, allocation or readback error must still fail.
    let limits = match required_limits(&available, bytes) {
        Err(reason) if binding == Binding::IfSupported => {
            eprintln!("Skipped full binding: {reason}");
            return Ok(());
        }
        result => result?,
    };
    let (device, queue) =
        cm_software::request_device(adapter, wgpu::Features::SHADER_INT64, limits)?;
    eprintln!(
        "B05 --full Q12 trace SHADER_INT64 enabled: {}",
        device.features().contains(wgpu::Features::SHADER_INT64)
    );
    if device.limits().max_storage_buffer_binding_size != bytes {
        return Err("B05 --full device did not expose the exact requested binding limit".into());
    }

    // No pipeline or buffer from the default device crosses this boundary.
    let upload = SnapshotGpu::new(&device, &packed)?;
    drop(packed);
    let cached = upload.with_q12_traversal(&device, Q12Traversal::LastLeaf)?;
    let mut capture = Capture::default();
    for (layer, expected) in layers.iter().enumerate() {
        let layer = layer as u32;
        let inputs = rays::packets((layer * SLAB_DEPTH) as i32);
        let hits = upload.trace_q12(&device, &queue, &inputs)?;
        capture.check(full, layer, &inputs, &hits)?;
        compare_leaf(&device, &queue, &upload, &cached, &inputs, &hits)?;
        if hits.as_slice() != expected {
            return Err(format!("B05 --full changed the hit records in layer {layer}").into());
        }
    }
    capture.report(Scene::Random)?;

    let inputs = seams::packets()?;
    let hits = upload.trace_q12(&device, &queue, &inputs)?;
    if inputs.len() != seams::COUNT || hits.len() != inputs.len() {
        return Err("incomplete B05 crossing batch".into());
    }
    compare_leaf(&device, &queue, &upload, &cached, &inputs, &hits)?;
    for (input, hit) in inputs.into_iter().zip(hits) {
        check_exact(full, input, hit)?;
        seams::validate(input, hit)?;
    }
    eprintln!(
        "B05 --full verified binding={bytes} identical_records={} cross_layer_hits={}",
        reference.len(),
        seams::COUNT,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_required_binding_grows_and_short_limits_fail_before_device_creation() {
        const BYTES: u64 = 138_495_320;
        let mut available = wgpu::Limits::default();
        assert!(required_limits(&available, BYTES).is_err());
        available.max_storage_buffer_binding_size = BYTES - 1;
        assert!(required_limits(&available, BYTES).is_err());
        available.max_storage_buffer_binding_size = BYTES;
        let exact = required_limits(&available, BYTES).unwrap();
        assert_eq!(exact, available);
        available.max_storage_buffer_binding_size *= 4;
        assert_eq!(required_limits(&available, BYTES).unwrap(), exact);
        available.max_buffer_size = BYTES - 1;
        assert!(required_limits(&available, BYTES).is_err());
    }
}
