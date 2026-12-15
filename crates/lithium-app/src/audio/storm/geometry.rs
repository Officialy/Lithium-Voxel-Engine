//! Worker preparation in a local metric frame. The app binds it to the world once.
use super::{StormKind, Template, map};
use anyhow::{Context, Result};
use glam::{DVec3, Vec3};
use lithium_atmosphere::lightning::{
    graph::ChannelGraph,
    growth::{
        AllClear, AttachmentContact, CandidateConstraint, CandidateNeighborhood, CandidateSegment,
        ConstraintFailure, ConstraintIdentity, SegmentDecision,
    },
    laboratory::{DipoleConfig, DipoleDischarge, GroundedConfig, GroundedDischarge},
    record::{AcceptedEvent, RecordLimits},
    schedule::EventKey,
    thunder::mapping::MappingPulse,
};
use lithium_core::{Ray, World, raycast::MAX_TOTAL_ITERATIONS};
use lithium_render::storm_channels::Channels;
use std::sync::Arc;

// A local conducting boundary; the application checks the finished geometry
// against terrain before publishing a grounded event.
struct Plane;
impl CandidateConstraint for Plane {
    fn identity(&self) -> ConstraintIdentity {
        ConstraintIdentity([1, 1, 0, 0])
    }
    fn classify(&mut self, s: &CandidateSegment) -> Result<SegmentDecision, ConstraintFailure> {
        Ok(if let Some(potential_v) = s.attachment_potential_v {
            if s.to_m[1] != 0.0 {
                return Err(ConstraintFailure::InvalidContact);
            }
            SegmentDecision::Contact(AttachmentContact {
                position_m: s.to_m,
                potential_v,
                contact_id: 1 + (s.to_cell[0] + 19 * s.to_cell[2]) as u64,
            })
        } else {
            SegmentDecision::Clear
        })
    }
}

impl StormKind {
    pub(super) fn at(self, serial: u64) -> Self {
        if self != Self::Mixed {
            return self;
        }
        match serial % 3 {
            0 => Self::Intracloud,
            1 => Self::Intercloud,
            _ => Self::Ground,
        }
    }
}

impl Template {
    pub(super) fn grow(lineage: u64, serial: u64, seed: u64, kind: StormKind) -> Result<Self> {
        let key = EventKey { lineage, serial };
        let kind = kind.at(serial);
        if kind == StormKind::Ground {
            let mut cfg = GroundedConfig::centimetre(seed);
            cfg.placement.spacing_m = 12.0;
            cfg.placement.origin_m = [-108., 0., -108.];
            let discharge = GroundedDischarge::generate(cfg, &mut Plane)?;
            return Self::finish(
                key,
                seed,
                kind,
                discharge.graph(),
                discharge.pulse(30_000.)?,
            );
        }
        let mut config = DipoleConfig {
            seed,
            ..Default::default()
        };
        if kind == StormKind::Intercloud {
            // Rotate the dipole into a horizontal charge separation before mapping.
            config.origin_m = [-360., -360., -360.];
        }
        let discharge = DipoleDischarge::generate_constrained(
            config,
            CandidateNeighborhood::Cubic26,
            &mut AllClear,
        )?;
        let pulse = discharge.pulse(30_000.)?;
        if kind == StormKind::Intercloud {
            let nodes = discharge.graph().nodes();
            let rotate = |[x, y, z]: [f64; 3]| [y, 430. - x, z];
            let mut rotated =
                ChannelGraph::new([0; 3], rotate(nodes[0].position_m), 0, nodes.len())?;
            for node in &nodes[1..] {
                rotated.append(
                    node.parent.context("missing parent")?,
                    rotate(node.position_m),
                    node.birth_time_us,
                    node.polarity.context("missing polarity")?,
                )?;
            }
            Self::finish(key, seed, kind, &rotated, pulse)
        } else {
            Self::finish(key, seed, kind, discharge.graph(), pulse)
        }
    }
    fn finish(
        key: EventKey,
        seed: u64,
        kind: StormKind,
        graph: &ChannelGraph,
        pulse: MappingPulse,
    ) -> Result<Self> {
        let mut second = pulse;
        second.pulse_id += 1;
        second.onset_time_us += 92_000;
        second.initial_current_share = 0.48;
        let event = AcceptedEvent::capture(
            key,
            seed,
            [2, kind as u64, 0, 0],
            graph,
            &[pulse, second],
            RecordLimits::default(),
        )?;
        let sound = map(seed, event.graph(), event.pulses())?;
        let mut center = DVec3::ZERO;
        let mut weight = 0.;
        for source in sound.emissions() {
            let power = f64::from(source.gain).powi(2);
            center += DVec3::from_array(source.position_m) * power;
            weight += power;
        }
        anyhow::ensure!(weight > 0., "empty discharge");
        let channels = Arc::new(Channels::prepare(event.graph(), seed)?);
        let contact = if kind == StormKind::Ground {
            Some(DVec3::from_array(graph.node(pulse.origin)?.position_m))
        } else {
            None
        };
        Ok(Self {
            sound,
            center: center / weight,
            onset_us: pulse.onset_time_us,
            kind,
            channels,
            contact,
        })
    }

    pub(super) fn placement(
        &self,
        world: &World,
        eye: DVec3,
        forward: DVec3,
        distance: f64,
    ) -> Option<DVec3> {
        let Some(contact) = self.contact else {
            return Some(eye + forward * distance);
        };
        // Bind the solved terminal point to a loaded upward-facing surface.
        // Reject any chord displaced into solid terrain by the translation.
        for range in [180., 96., 48., 24., 12.] {
            let ray = Ray::from_world(eye + forward * range + DVec3::Y * 64., Vec3::NEG_Y);
            let Some(hit) = world.raycast(ray, 160.) else {
                continue;
            };
            if hit.object.is_some() || hit.normal.y != 1 || !world.materials.solid(hit.material) {
                continue;
            }
            let anchor = ray.at_world(hit.t) - contact;
            let clear = self.channels.chords().all(|[a, b]| {
                let delta = b - a;
                let r = Ray::from_world(anchor + a.as_dvec3(), delta);
                let trace = world.trace(r, 0., (delta.length() - 0.001).max(0.));
                trace.iterations < MAX_TOTAL_ITERATIONS && trace.hit.is_none()
            });
            if clear {
                return Some(anchor);
            }
        }
        None
    }
}
