//! Bounded projection of prepared physical channels for the ordinary renderer.

use crate::Camera;
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, UVec2, Vec2, Vec3, Vec4};
use lithium_atmosphere::lightning::{
    graph::ChannelGraph,
    refinement::{RefinedChannel, RefinementConfig, RefinementError},
};
use std::sync::Arc;

/// Immutable presentation geometry. Birth times belong to the physical graph.
#[derive(Debug, PartialEq)]
pub struct Channels {
    segments: Vec<Segment>,
}

#[derive(Debug, PartialEq)]
struct Segment {
    ends: [Vec3; 2],
    birth: [u64; 2],
    gain: f32,
}

/// A device-cursor sample, relative to the same world anchor as the sound.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelFrame {
    /// Shared worker-prepared geometry.
    pub channels: Arc<Channels>,
    /// World position of the local graph origin in metres.
    pub anchor: DVec3,
    /// Time from leader initiation in microseconds.
    pub age_us: u64,
    /// Current flash envelope after onset, zero for a leader.
    pub intensity: f32,
    /// True once the first stroke arrives.
    pub fired: bool,
}

impl Channels {
    /// Subdivide each chord four times in the visual path, preserving junctions.
    pub fn prepare(graph: &ChannelGraph, seed: u64) -> Result<Self, RefinementError> {
        let channel = RefinedChannel::new(
            graph,
            RefinementConfig {
                depth: 2,
                roughness: 0.14,
                seed,
                max_segments: 768,
                ..Default::default()
            },
        )?;
        let mut weight = vec![1u32; graph.nodes().len()];
        for node in graph.nodes().iter().rev() {
            if let Some(p) = node.parent {
                weight[p.index()] += weight[node.id.index()];
            }
        }
        let mut segments = Vec::with_capacity(channel.segment_count());
        for edge in channel.edges() {
            let gain = 0.16 + 0.84 * (weight[edge.child.index()] as f32 / weight[0] as f32).sqrt();
            for pair in channel.points()[edge.point_range()].windows(2) {
                segments.push(Segment {
                    ends: std::array::from_fn(|i| DVec3::from_array(pair[i].position_m).as_vec3()),
                    birth: [pair[0].birth_time_us, pair[1].birth_time_us],
                    gain,
                });
            }
        }
        Ok(Self { segments })
    }
    /// Local line endpoints for host placement checks.
    pub fn chords(&self) -> impl Iterator<Item = [Vec3; 2]> + '_ {
        self.segments.iter().map(|s| s.ends)
    }
    /// Number of visible-detail line pieces before clipping.
    pub fn len(&self) -> usize {
        self.segments.len()
    }
    /// Whether the graph contains no edges.
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }
}

/// WGSL twin StormLines. One bound per twelve consecutive pieces.
/// Two packed viewport positions, paired camera distances in decimetres and gain bits.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Zeroable, Pod)]
pub(crate) struct StormLines {
    pub header: [u32; 4],
    bounds: [[f32; 4]; 64],
    pieces: [[[u32; 4]; 12]; 64],
}
const _: () = assert!(size_of::<StormLines>() == 13328);

fn packed(p: Vec2) -> u32 {
    let q = ((p + Vec2::splat(0.5)) * 32767.5).round().as_uvec2();
    q.x.min(65535) | (q.y.min(65535) << 16)
}

// Clip against a padded viewport in homogeneous coordinates. Interpolating
// before the divide also preserves the near-plane crossing of a close leader.
fn clip(a: Vec4, b: Vec4) -> Option<(f32, f32)> {
    let planes = |v: Vec4| {
        [
            v.w - 0.05,
            2.0 * v.w - v.x,
            2.0 * v.w + v.x,
            2.0 * v.w - v.y,
            2.0 * v.w + v.y,
        ]
    };
    let (mut lo, mut hi) = (0f32, 1f32);
    for (x, y) in planes(a).into_iter().zip(planes(b)) {
        if x < 0.0 && y < 0.0 {
            return None;
        }
        if x < 0.0 {
            lo = lo.max(x / (x - y));
        }
        if y < 0.0 {
            hi = hi.min(x / (x - y));
        }
    }
    (lo <= hi).then_some((lo, hi))
}

impl StormLines {
    pub(crate) fn project(&mut self, frame: &ChannelFrame, camera: &Camera, size: UVec2) {
        self.header = [0; 4];
        let offset = (frame.anchor - camera.position).as_vec3();
        let vp = camera.view_proj_centered(size.x as f32 / size.y.max(1) as f32);
        let uv = |p: Vec4| Vec2::new(p.x, -p.y) * (0.5 / p.w) + Vec2::splat(0.5);
        let mut low = Vec2::ONE;
        let mut high = Vec2::ZERO;
        for s in &frame.channels.segments {
            if frame.age_us < s.birth[0] {
                continue;
            }
            let f = ((frame.age_us - s.birth[0]) as f32 / (s.birth[1] - s.birth[0]).max(1) as f32)
                .min(1.0);
            let a = offset + s.ends[0];
            let b = offset + s.ends[0].lerp(s.ends[1], f);
            let (p, q) = (vp * a.extend(1.0), vp * b.extend(1.0));
            let Some((lo, hi)) = clip(p, q) else { continue };
            let (x, y) = (uv(p.lerp(q, lo)), uv(p.lerp(q, hi)));
            let n = self.header[0] as usize;
            if n.is_multiple_of(12) {
                low = Vec2::ONE;
                high = Vec2::ZERO;
            }
            low = low.min(x).min(y);
            high = high.max(x).max(y);
            self.bounds[n / 12] = [low.x, low.y, high.x, high.y];
            let d = |t| (a.lerp(b, t).length() * 10.0).ceil().clamp(1.0, 65535.0) as u32;
            let gain = if frame.fired {
                frame.intensity * s.gain
            } else {
                0.035 * s.gain
            };
            self.pieces[n / 12][n % 12] =
                [packed(x), packed(y), d(lo) | (d(hi) << 16), gain.to_bits()];
            self.header[0] += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_crossing_and_invisible_edges() {
        let a = Vec4::new(0., 0., 0., -1.);
        let b = Vec4::new(0., 0., 0., 1.);
        assert!(clip(a, a).is_none());
        assert!(clip(a, b).unwrap().0 > 0.5);
        assert!(clip(Vec4::new(4., 0., 0., 1.), Vec4::new(5., 0., 0., 1.)).is_none());
        assert_eq!(clip(b, b), Some((0., 1.)));
    }
}
