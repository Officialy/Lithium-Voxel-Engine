use super::*;

pub(in super::super) fn destination(device: &wgpu::Device, bytes: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("centimetre explicit test capture"),
        size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}

pub(in super::super) fn read_bytes(device: &wgpu::Device, buffer: &wgpu::Buffer) -> Vec<u8> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    buffer.map_async(wgpu::MapMode::Read, .., move |result| {
        let _ = sender.send(result);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    receiver.recv().unwrap().unwrap();
    let view = buffer.slice(..).get_mapped_range().unwrap();
    let bytes = view.to_vec();
    drop(view);
    buffer.unmap();
    bytes
}

pub(in super::super) struct HitReadback(wgpu::Buffer);

impl HitReadback {
    pub(in super::super) fn encode(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::Buffer,
        count: usize,
    ) -> Self {
        let bytes = count as u64 * 48;
        let readback = destination(device, bytes);
        encoder.copy_buffer_to_buffer(source, 0, &readback, 0, bytes);
        Self(readback)
    }

    pub(in super::super) fn read(self, device: &wgpu::Device) -> Vec<CmHit> {
        read_bytes(device, &self.0)
            .as_chunks::<48>()
            .0
            .iter()
            .map(|bytes| bytemuck::pod_read_unaligned(bytes))
            .collect()
    }
}

pub(in super::super) struct Pixels {
    pub(in super::super) rgba: Vec<[u8; 4]>,
    pub(in super::super) flags: Vec<u32>,
}

pub(in super::super) struct ImageReadback {
    color: wgpu::Buffer,
    status: wgpu::Buffer,
    size: UVec2,
    row_bytes: u32,
}

impl ImageReadback {
    pub(in super::super) fn encode(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::Texture,
        status: &wgpu::Texture,
        size: UVec2,
    ) -> Self {
        assert_eq!(color.format(), wgpu::TextureFormat::Rgba8Unorm);
        assert_eq!(status.format(), wgpu::TextureFormat::R32Uint);
        let row_bytes = (size.x * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let copy = |encoder: &mut wgpu::CommandEncoder, texture| {
            let buffer = destination(device, u64::from(row_bytes) * u64::from(size.y));
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row_bytes),
                        rows_per_image: Some(size.y),
                    },
                },
                wgpu::Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                },
            );
            buffer
        };
        Self {
            color: copy(encoder, color),
            status: copy(encoder, status),
            size,
            row_bytes,
        }
    }

    pub(in super::super) fn read(self, device: &wgpu::Device) -> Pixels {
        let color = read_bytes(device, &self.color);
        let status = read_bytes(device, &self.status);
        let mut pixels = Pixels {
            rgba: Vec::new(),
            flags: Vec::new(),
        };
        for row in 0..self.size.y as usize {
            let start = row * self.row_bytes as usize;
            let end = start + self.size.x as usize * 4;
            pixels
                .rgba
                .extend_from_slice(color[start..end].as_chunks::<4>().0);
            pixels.flags.extend(
                status[start..end]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|bytes| u32::from_le_bytes(*bytes)),
            );
        }
        pixels
    }
}
