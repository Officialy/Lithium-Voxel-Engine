//! Explicit blocking capture, kept outside ordinary GPU frame recording.

use super::cm_preview::Result;
use lithium_render::cm_gpu::CmHit;

/// Copy and read only the requested result prefix after prior submissions.
pub(super) fn hits(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    source: &wgpu::Buffer,
    count: usize,
) -> Result<Vec<CmHit>> {
    records(device, queue, source, count)
}

/// Read a prefix of a typed storage buffer during explicit validation.
pub(super) fn records<T: bytemuck::Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    source: &wgpu::Buffer,
    count: usize,
) -> Result<Vec<T>> {
    let bytes = count
        .checked_mul(size_of::<T>())
        .ok_or("capture size overflow")?;
    if bytes == 0 || bytes as u64 > source.size() {
        return Err("invalid capture prefix".into());
    }
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cm explicit preview capture"),
        size: bytes as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(source, 0, &readback, 0, bytes as u64);
    queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    readback.map_async(wgpu::MapMode::Read, .., move |result| {
        let _ = sender.send(result);
    });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    receiver.recv()??;
    let mapped = readback.slice(..).get_mapped_range()?;
    let results = bytemuck::try_cast_slice(&mapped)
        .map_err(|_| "capture record layout mismatch")?
        .to_vec();
    drop(mapped);
    readback.unmap();
    Ok(results)
}
