use super::*;
use crate::lightning::graph::{LeaderPolarity, NodeId};
use crate::lightning::pulse::{HeidlerConfig, HeidlerPulse, MtleConfig};

fn fixture() -> (ChannelGraph, [MappingPulse; 2]) {
    let mut graph =
        ChannelGraph::new([i64::MIN + 128, i64::MAX - 128, -7], [-0.0, 0.0, 0.0], 5, 8).unwrap();
    let a = graph
        .append(NodeId(0), [1.25, 0.0, -0.0], 6, LeaderPolarity::Positive)
        .unwrap();
    let contact = graph
        .append(a, [1.25, 2.5, 0.0], 7, LeaderPolarity::Positive)
        .unwrap();
    graph
        .append(NodeId(0), [0.0, 0.0, 3.75], 8, LeaderPolarity::Negative)
        .unwrap();
    let primary = MappingPulse {
        pulse_id: 3,
        origin: contact,
        onset_time_us: 100,
        envelope: HeidlerPulse::new(HeidlerConfig {
            peak_current_a: 30_000.0,
            rise_time_s: 2e-6,
            decay_time_s: 50e-6,
            exponent: 3.0,
        })
        .unwrap(),
        propagation: MtleConfig {
            speed_m_per_s: 1e8,
            attenuation_length_m: 1500.0,
        },
        integration_duration_s: 0.02,
        initial_current_share: 1.0,
    };
    let restrike = MappingPulse {
        pulse_id: 20,
        onset_time_us: 40_100,
        ..primary
    };
    (graph, [restrike, primary])
}

fn event() -> AcceptedEvent {
    let (graph, pulses) = fixture();
    AcceptedEvent::capture(
        EventKey {
            lineage: 91,
            serial: 37,
        },
        0x0102_0304_0506_0708,
        [11, 22, 33, 44],
        &graph,
        &pulses,
        RecordLimits::default(),
    )
    .unwrap()
}

#[test]
fn canonical_bytes_restore_exact_accepted_nodes_pulse_roots_and_preparation_identity() {
    let original = event();
    let bytes = original.encode(RecordLimits::default()).unwrap();
    assert_eq!(&bytes[..8], b"LSTORM\0\0");
    assert_eq!(&bytes[8..10], &1_u16.to_le_bytes());
    assert_eq!(&bytes[28..36], &[8, 7, 6, 5, 4, 3, 2, 1]);
    assert_eq!(
        bytes.len(),
        codec::HEADER_BYTES + 4 * codec::NODE_BYTES + 2 * codec::PULSE_BYTES
    );
    let restored = AcceptedEvent::decode(&bytes, RecordLimits::default()).unwrap();
    assert_eq!(restored.key(), original.key());
    assert_eq!(restored.source_seed(), original.source_seed());
    assert_eq!(restored.provenance(), original.provenance());
    assert_eq!(restored.graph().anchor_cm(), original.graph().anchor_cm());
    assert_eq!(restored.graph().nodes(), original.graph().nodes());
    for (a, b) in restored
        .graph()
        .nodes()
        .iter()
        .zip(original.graph().nodes())
    {
        assert_eq!(
            a.position_m.map(f64::to_bits),
            b.position_m.map(f64::to_bits)
        );
    }
    assert_eq!(restored.pulses()[0].pulse_id, 3);
    assert_eq!(restored.pulses()[0].origin, NodeId(2));
    for (a, b) in restored.pulses().iter().zip(original.pulses()) {
        assert_eq!(a.envelope.config(), b.envelope.config());
        assert_eq!(a.propagation, b.propagation);
        assert_eq!(a.onset_time_us, b.onset_time_us);
        assert_eq!(
            a.initial_current_share.to_bits(),
            b.initial_current_share.to_bits()
        );
    }
    assert_eq!(restored.encode(RecordLimits::default()).unwrap(), bytes);
}

#[test]
fn duplicate_pulse_ids_empty_pulses_and_count_or_byte_budgets_fail_admission() {
    let (graph, pulses) = fixture();
    let key = EventKey {
        lineage: 1,
        serial: 0,
    };
    assert!(matches!(
        AcceptedEvent::capture(key, 0, [0; 4], &graph, &[], RecordLimits::default()),
        Err(RecordError::PulseBudget)
    ));
    assert!(matches!(
        AcceptedEvent::capture(
            key,
            0,
            [0; 4],
            &graph,
            &[pulses[0]; 2],
            RecordLimits::default()
        ),
        Err(RecordError::DuplicatePulseId)
    ));
    assert!(matches!(
        AcceptedEvent::capture(
            key,
            0,
            [0; 4],
            &graph,
            &pulses,
            RecordLimits {
                max_nodes: 3,
                ..Default::default()
            }
        ),
        Err(RecordError::NodeBudget)
    ));
    let original = event();
    let bytes = original.encode(RecordLimits::default()).unwrap();
    assert!(matches!(
        AcceptedEvent::decode(
            &bytes,
            RecordLimits {
                max_bytes: bytes.len(),
                ..Default::default()
            }
        ),
        Err(RecordError::ByteBudget)
    ));
    let mut node_count = bytes.clone();
    node_count[92..96].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        AcceptedEvent::decode(&node_count, RecordLimits::default()),
        Err(RecordError::NodeBudget)
    ));
    let mut pulse_count = bytes;
    pulse_count[96..100].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        AcceptedEvent::decode(&pulse_count, RecordLimits::default()),
        Err(RecordError::PulseBudget)
    ));
}

#[test]
fn wrong_versions_flags_lengths_and_trailing_data_are_explicit_errors() {
    let bytes = event().encode(RecordLimits::default()).unwrap();
    let mut version = bytes.clone();
    version[8..10].copy_from_slice(&2_u16.to_le_bytes());
    assert!(matches!(
        AcceptedEvent::decode(&version, RecordLimits::default()),
        Err(RecordError::UnsupportedVersion(2))
    ));
    let mut flags = bytes.clone();
    flags[10] = 1;
    assert!(matches!(
        AcceptedEvent::decode(&flags, RecordLimits::default()),
        Err(RecordError::InvalidHeader)
    ));
    for length in [0, 8, 99, bytes.len() - 1] {
        assert!(matches!(
            AcceptedEvent::decode(&bytes[..length], RecordLimits::default()),
            Err(RecordError::Truncated)
        ));
    }
    let mut trailing = bytes;
    trailing.push(0);
    assert!(matches!(
        AcceptedEvent::decode(&trailing, RecordLimits::default()),
        Err(RecordError::TrailingBytes)
    ));
}

#[test]
fn malformed_topology_geometry_and_pulse_payload_never_load_as_accepted_data() {
    let bytes = event().encode(RecordLimits::default()).unwrap();
    let second_node = codec::HEADER_BYTES + codec::NODE_BYTES;
    let mut duplicate_node = bytes.clone();
    duplicate_node[second_node..second_node + 4].copy_from_slice(&0_u32.to_le_bytes());
    assert!(matches!(
        AcceptedEvent::decode(&duplicate_node, RecordLimits::default()),
        Err(RecordError::NonCanonicalNode)
    ));
    let mut forward_parent = bytes.clone();
    forward_parent[second_node + 4..second_node + 8].copy_from_slice(&2_u32.to_le_bytes());
    assert!(matches!(
        AcceptedEvent::decode(&forward_parent, RecordLimits::default()),
        Err(RecordError::NonCanonicalNode)
    ));
    let mut nan = bytes.clone();
    nan[second_node + 8..second_node + 16].copy_from_slice(&f64::NAN.to_bits().to_le_bytes());
    assert!(matches!(
        AcceptedEvent::decode(&nan, RecordLimits::default()),
        Err(RecordError::Graph(GraphError::NonFiniteGeometry))
    ));
    let pulse = codec::HEADER_BYTES + 4 * codec::NODE_BYTES;
    let mut duplicate_pulse = bytes.clone();
    duplicate_pulse[pulse + codec::PULSE_BYTES..pulse + codec::PULSE_BYTES + 8]
        .copy_from_slice(&3_u64.to_le_bytes());
    assert!(matches!(
        AcceptedEvent::decode(&duplicate_pulse, RecordLimits::default()),
        Err(RecordError::DuplicatePulseId)
    ));
    let mut invalid_root = bytes.clone();
    invalid_root[pulse + 8..pulse + 12].copy_from_slice(&99_u32.to_le_bytes());
    assert!(matches!(
        AcceptedEvent::decode(&invalid_root, RecordLimits::default()),
        Err(RecordError::Mapping(MappingError::InvalidPulse))
    ));
    let mut unborn = bytes.clone();
    unborn[pulse + 16..pulse + 24].copy_from_slice(&0_u64.to_le_bytes());
    assert!(matches!(
        AcceptedEvent::decode(&unborn, RecordLimits::default()),
        Err(RecordError::Mapping(MappingError::ChannelNotBorn))
    ));
    let mut invalid_shape = bytes;
    invalid_shape[pulse + 32..pulse + 40].copy_from_slice(&0_u64.to_le_bytes());
    assert!(matches!(
        AcceptedEvent::decode(&invalid_shape, RecordLimits::default()),
        Err(RecordError::Pulse(PulseError::InvalidConfiguration))
    ));
}
