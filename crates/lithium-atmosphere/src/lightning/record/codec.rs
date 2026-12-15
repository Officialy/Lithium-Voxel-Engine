use super::{AcceptedEvent, RecordError, RecordLimits, preflight};
use crate::lightning::graph::{ChannelGraph, LeaderPolarity, NodeId};
use crate::lightning::pulse::{HeidlerConfig, HeidlerPulse, MtleConfig};
use crate::lightning::schedule::EventKey;
use crate::lightning::thunder::mapping::MappingPulse;

const MAGIC: [u8; 8] = *b"LSTORM\0\0";
const VERSION: u16 = 1;
pub(super) const HEADER_BYTES: usize = 100;
pub(super) const NODE_BYTES: usize = 44;
pub(super) const PULSE_BYTES: usize = 88;

impl AcceptedEvent {
    /// Encode one canonical version-one little-endian graph/pulse record.
    pub fn encode(&self, limits: RecordLimits) -> Result<Vec<u8>, RecordError> {
        let bytes = self.validate_storage(limits)?;
        let mut out = Vec::new();
        out.try_reserve_exact(bytes)
            .map_err(|_| RecordError::Allocation)?;
        if out.capacity()
            + self.graph.allocated_bytes()
            + self.pulses.capacity() * size_of::<MappingPulse>()
            > limits.max_bytes
        {
            return Err(RecordError::ByteBudget);
        }
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        for value in [self.key.lineage, self.key.serial, self.source_seed] {
            u64_to(&mut out, value);
        }
        for value in self.provenance {
            u64_to(&mut out, value);
        }
        for value in self.graph.anchor_cm() {
            out.extend_from_slice(&value.to_le_bytes());
        }
        u32_to(&mut out, self.graph.nodes().len() as u32);
        u32_to(&mut out, self.pulses.len() as u32);
        for node in self.graph.nodes() {
            u32_to(&mut out, node.id.0);
            u32_to(&mut out, node.parent.map_or(u32::MAX, |parent| parent.0));
            for coordinate in node.position_m {
                u64_to(&mut out, coordinate.to_bits());
            }
            u64_to(&mut out, node.birth_time_us);
            out.push(match node.polarity {
                None => 0,
                Some(LeaderPolarity::Positive) => 1,
                Some(LeaderPolarity::Negative) => 2,
            });
            out.extend_from_slice(&[0; 3]);
        }
        for pulse in &self.pulses {
            u64_to(&mut out, pulse.pulse_id);
            u32_to(&mut out, pulse.origin.0);
            u32_to(&mut out, 0);
            u64_to(&mut out, pulse.onset_time_us);
            let shape = pulse.envelope.config();
            for value in [
                shape.peak_current_a,
                shape.rise_time_s,
                shape.decay_time_s,
                shape.exponent,
                pulse.propagation.speed_m_per_s,
                pulse.propagation.attenuation_length_m,
                pulse.integration_duration_s,
                pulse.initial_current_share,
            ] {
                u64_to(&mut out, value.to_bits());
            }
        }
        debug_assert_eq!(out.len(), bytes);
        Ok(out)
    }

    /// Decode accepted topology directly, with exact length/version and admission.
    ///
    /// Node and pulse counts plus combined payload budget are checked before any
    /// graph/pulse allocation. No field solve, random selection or world edit runs.
    pub fn decode(bytes: &[u8], limits: RecordLimits) -> Result<Self, RecordError> {
        if bytes.len() > limits.max_bytes {
            return Err(RecordError::ByteBudget);
        }
        let mut reader = Reader { bytes, cursor: 0 };
        if reader.take::<8>()? != MAGIC {
            return Err(RecordError::InvalidHeader);
        }
        let version = u16::from_le_bytes(reader.take()?);
        if version != VERSION {
            return Err(RecordError::UnsupportedVersion(version));
        }
        if reader.take::<2>()? != [0; 2] {
            return Err(RecordError::InvalidHeader);
        }
        let key = EventKey {
            lineage: reader.u64()?,
            serial: reader.u64()?,
        };
        let source_seed = reader.u64()?;
        let provenance = [reader.u64()?, reader.u64()?, reader.u64()?, reader.u64()?];
        let anchor = [reader.i64()?, reader.i64()?, reader.i64()?];
        let node_count = reader.u32()? as usize;
        let pulse_count = reader.u32()? as usize;
        let expected = preflight(node_count, pulse_count, limits)?;
        match bytes.len().cmp(&expected) {
            std::cmp::Ordering::Less => return Err(RecordError::Truncated),
            std::cmp::Ordering::Greater => return Err(RecordError::TrailingBytes),
            std::cmp::Ordering::Equal => {}
        }
        let root = reader.node(0)?;
        let mut graph = ChannelGraph::new(anchor, root.position_m, root.birth_time_us, node_count)?;
        for serial in 1..node_count {
            let node = reader.node(serial as u32)?;
            graph.append(
                node.parent.ok_or(RecordError::NonCanonicalNode)?,
                node.position_m,
                node.birth_time_us,
                node.polarity.ok_or(RecordError::NonCanonicalNode)?,
            )?;
        }
        let mut pulses = Vec::<MappingPulse>::new();
        pulses
            .try_reserve_exact(pulse_count)
            .map_err(|_| RecordError::Allocation)?;
        for _ in 0..pulse_count {
            let pulse = reader.pulse()?;
            if pulses
                .last()
                .is_some_and(|previous| previous.pulse_id >= pulse.pulse_id)
            {
                return Err(RecordError::DuplicatePulseId);
            }
            pulse.validate_for_graph(&graph)?;
            pulses.push(pulse);
        }
        let event = Self {
            key,
            source_seed,
            provenance,
            graph,
            pulses,
        };
        event.validate_storage(limits)?;
        Ok(event)
    }
}

fn u64_to(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn u32_to(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

struct Reader<'a> {
    bytes: &'a [u8],
    cursor: usize,
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], RecordError> {
        let end = self.cursor.checked_add(N).ok_or(RecordError::Truncated)?;
        let bytes = self
            .bytes
            .get(self.cursor..end)
            .ok_or(RecordError::Truncated)?;
        let result = bytes.try_into().map_err(|_| RecordError::Truncated)?;
        self.cursor = end;
        Ok(result)
    }
    fn u64(&mut self) -> Result<u64, RecordError> {
        Ok(u64::from_le_bytes(self.take()?))
    }
    fn u32(&mut self) -> Result<u32, RecordError> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn i64(&mut self) -> Result<i64, RecordError> {
        Ok(i64::from_le_bytes(self.take()?))
    }
    fn f64(&mut self) -> Result<f64, RecordError> {
        Ok(f64::from_bits(self.u64()?))
    }

    fn node(&mut self, expected: u32) -> Result<crate::lightning::graph::ChannelNode, RecordError> {
        let id = self.u32()?;
        let parent = self.u32()?;
        let position_m = [self.f64()?, self.f64()?, self.f64()?];
        let birth_time_us = self.u64()?;
        let polarity = match self.take::<1>()?[0] {
            0 => None,
            1 => Some(LeaderPolarity::Positive),
            2 => Some(LeaderPolarity::Negative),
            _ => return Err(RecordError::NonCanonicalNode),
        };
        if self.take::<3>()? != [0; 3] {
            return Err(RecordError::InvalidHeader);
        }
        if id != expected
            || (id == 0 && (parent != u32::MAX || polarity.is_some()))
            || (id != 0 && (parent >= id || polarity.is_none()))
        {
            return Err(RecordError::NonCanonicalNode);
        }
        Ok(crate::lightning::graph::ChannelNode {
            id: NodeId(id),
            parent: (parent != u32::MAX).then_some(NodeId(parent)),
            position_m,
            birth_time_us,
            polarity,
        })
    }

    fn pulse(&mut self) -> Result<MappingPulse, RecordError> {
        let pulse_id = self.u64()?;
        let origin = NodeId(self.u32()?);
        if self.u32()? != 0 {
            return Err(RecordError::InvalidHeader);
        }
        let onset_time_us = self.u64()?;
        let envelope = HeidlerPulse::new(HeidlerConfig {
            peak_current_a: self.f64()?,
            rise_time_s: self.f64()?,
            decay_time_s: self.f64()?,
            exponent: self.f64()?,
        })?;
        Ok(MappingPulse {
            pulse_id,
            origin,
            onset_time_us,
            envelope,
            propagation: MtleConfig {
                speed_m_per_s: self.f64()?,
                attenuation_length_m: self.f64()?,
            },
            integration_duration_s: self.f64()?,
            initial_current_share: self.f64()?,
        })
    }
}
