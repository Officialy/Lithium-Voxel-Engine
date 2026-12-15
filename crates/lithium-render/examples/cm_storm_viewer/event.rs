//! One field-grown physical event feeds both the acoustic map and visual exposure.

use crate::{
    Result,
    audio::{CLAPS, ROLLS},
    exposure::ExposureBank,
    scene,
};
use lithium_atmosphere::lightning::{
    graph::ChannelGraph,
    laboratory::{DipoleConfig, DipoleDischarge, GroundedConfig, GroundedDischarge},
    pulse::{HeidlerConfig, HeidlerPulse},
    record::{AcceptedEvent, RecordLimits},
    refinement::RefinementConfig,
    schedule::EventKey,
    thunder::mapping::MappingPulse,
    thunder::mapping::{MappedThunder, MappingConfig, MappingLimits, SourcePalette},
};
use lithium_render::cm_electrical::{
    ElectricalBudget, ElectricalConstraint, ElectricalMaterial, ElectricalProfile,
};
use lithium_render::cm_lightning::{
    LightningLimits, LightningStyle, PreparedLightning,
    storm::{StormCloud, StormTransportConfig},
};
use std::{fmt::Write, sync::Arc, time::Instant};

/// Immutable preparation, retained across replays without growing another graph.
pub(super) struct StormEvent {
    pub visual: Arc<PreparedLightning>,
    pub sound: Arc<MappedThunder>,
    pub exposure: ExposureBank,
    pub graph_csv: String,
    pub pulse_onsets_us: [u64; 2],
    pub branch_points: usize,
    pub growth_ms: f64,
    pub transport: Option<StormTransportConfig>,
    pub attachment: Option<serde_json::Value>,
    pub accepted_record: Vec<u8>,
    pub persistent_key: EventKey,
    pub source_seed: u64,
    pub mode: &'static str,
    pub physical_validation: Option<serde_json::Value>,
}

impl StormEvent {
    /// Called on the common background work pool before creating a frame owner.
    pub fn prepare(seed: u64) -> Result<Self> {
        let start = Instant::now();
        let discharge = DipoleDischarge::generate(DipoleConfig::centimetre(seed))?;
        let growth_ms = start.elapsed().as_secs_f64() * 1000.0;
        Self::finish(
            seed,
            discharge.graph(),
            discharge.pulse(30_000.0)?,
            discharge.branch_points(),
            growth_ms,
            ("r07", 0),
            None,
        )
    }

    /// Voxel-validated fixed-potential attachment, prepared before runtime owners.
    pub fn prepare_grounded(seed: u64, scenes: &scene::Scenes) -> Result<Self> {
        let start = Instant::now();
        let key = scene::SceneKey::default();
        let snapshot = scenes.snapshot(key);
        let mut profile = ElectricalProfile::new(snapshot.registry())?;
        profile.set(1, ElectricalMaterial::Grounded { potential_v: 0.0 })?;
        for id in 2..=4 {
            profile.set(id, ElectricalMaterial::Insulator)?;
        }
        let mut constraint =
            ElectricalConstraint::new(key.id(), snapshot, &profile, ElectricalBudget::default())?;
        let discharge =
            GroundedDischarge::generate(GroundedConfig::centimetre(seed), &mut constraint)?;
        let contact = discharge.attachment();
        let voxel = constraint
            .contact(contact.contact.contact_id)
            .ok_or("missing grounded voxel receipt")?;
        let solved = discharge.final_field();
        let (queries, reserved_probes) = constraint.work();
        let attachment = serde_json::json!({
            "model": "prescribed-potential-grounded-leader", "neighborhood": "length-normalized-cubic26",
            "field_cell": contact.cell, "graph_node": contact.node.0,
            "position_m": contact.contact.position_m, "voxel_cm": voxel.cell_cm, "entry_faces": voxel.entry_faces,
            "material": voxel.material, "potential_v": voxel.potential_v,
            "snapshot_revision": snapshot.revision(), "final_converged": solved.converged,
            "final_residual_v": solved.residual_v, "final_iterations": solved.iterations,
            "candidate_queries": queries, "reserved_tree_probes": reserved_probes,
            "return_pulse_root": contact.node.0,
        });
        Self::finish(
            seed,
            discharge.graph(),
            discharge.pulse(30_000.0)?,
            discharge.branch_points(),
            start.elapsed().as_secs_f64() * 1000.0,
            ("grounded", snapshot.revision()),
            Some(attachment),
        )
    }

    /// Retained floating in-cloud reference with richer directions and exact voxel constraints.
    pub fn prepare_intracloud(seed: u64, scenes: &scene::Scenes) -> Result<Self> {
        let start = Instant::now();
        let key = scene::SceneKey::default();
        let snapshot = scenes.snapshot(key);
        let mut profile = ElectricalProfile::new(snapshot.registry())?;
        profile.set(1, ElectricalMaterial::Grounded { potential_v: 0.0 })?;
        for id in 2..=4 {
            profile.set(id, ElectricalMaterial::Insulator)?;
        }
        let mut constraint =
            ElectricalConstraint::new(key.id(), snapshot, &profile, ElectricalBudget::default())?;
        let discharge = DipoleDischarge::generate_constrained(
            DipoleConfig::centimetre(seed),
            lithium_atmosphere::lightning::growth::CandidateNeighborhood::Cubic26,
            &mut constraint,
        )?;
        let solved = discharge.final_field();
        let (queries, reserved_probes) = constraint.work();
        let mut event = Self::finish(
            seed,
            discharge.graph(),
            discharge.pulse(30_000.0)?,
            discharge.branch_points(),
            start.elapsed().as_secs_f64() * 1000.0,
            ("intracloud", snapshot.revision()),
            None,
        )?;
        event.physical_validation = Some(
            serde_json::json!({"neighborhood":"length-normalized-cubic26",
            "snapshot_revision":snapshot.revision(), "candidate_queries":queries,"reserved_tree_probes":reserved_probes,
            "final_converged":solved.converged, "final_residual_v":solved.residual_v,"final_iterations":solved.iterations,
            "stop":format!("{:?}",discharge.stop()),"ground_attachment":false}),
        );
        Ok(event)
    }

    /// Explicitly authored bounded cloud tier; coordinates are local to the snapshot.
    pub fn enable_clouds(&mut self) -> Result<()> {
        let anchor = scene::window()?.anchor_cm();
        self.transport = Some(StormTransportConfig {
            cloud: StormCloud {
                center_cm: [-anchor[0] as f32, 400.0, -anchor[2] as f32],
                radii_cm: [280.0, 175.0, 280.0],
                extinction_per_cm: 0.018,
                albedo: 0.9,
                gain_cm2: 4_096.0,
            },
            grid: [16; 3],
            // 320×240×8×512 is admitted explicitly rather than hidden in a default.
            max_trace_probes: 1 << 29,
            ..Default::default()
        });
        Ok(())
    }

    fn finish(
        seed: u64,
        graph: &ChannelGraph,
        primary: MappingPulse,
        branch_points: usize,
        growth_ms: f64,
        (mode, revision): (&'static str, u64),
        attachment: Option<serde_json::Value>,
    ) -> Result<Self> {
        let mut restrike = primary;
        restrike.pulse_id = 2;
        restrike.onset_time_us += 40_000;
        restrike.envelope = HeidlerPulse::new(HeidlerConfig {
            peak_current_a: 18_000.0,
            ..primary.envelope.config()
        })?;
        let pulses = [primary, restrike];
        let limits = RecordLimits {
            max_nodes: 192,
            max_pulses: 2,
            max_bytes: 1 << 20,
        };
        let persistent_key = EventKey {
            lineage: 0x4c49_5448_5354_4f52,
            serial: 0,
        };
        // Provenance is the explicit authored viewer contract, not an arbitrary world's save identity.
        let accepted = AcceptedEvent::capture(
            persistent_key,
            seed,
            [
                8,
                0x7474_7474_7474_7474,
                revision,
                match mode {
                    "grounded" => 1,
                    "intracloud" => 2,
                    _ => 0,
                },
            ],
            graph,
            &pulses,
            limits,
        )?;
        let accepted_record = accepted.encode(limits)?;
        let loaded = AcceptedEvent::decode(&accepted_record, limits)?;
        if loaded.encode(limits)? != accepted_record {
            return Err("accepted storm record is not canonical".into());
        }
        // Both consumers deliberately use the decoded accepted topology/pulses; no regrowth on load.
        let graph = loaded.graph();
        let pulses = loaded.pulses();
        let seed = loaded.source_seed();
        let sound = Arc::new(MappedThunder::prepare(
            graph,
            pulses,
            SourcePalette {
                claps: &CLAPS,
                rolls: &ROLLS,
            },
            MappingConfig {
                cell_size_m: 2.0,
                max_edge_length_m: 1.0,
                clap_distance_m: 100.0 / 128.0,
                reference_heating_a2_s_m: 1.0e4,
                pressure_scale: 0.65,
                max_total_pressure_gain: 4.0,
                seed,
            },
            MappingLimits {
                max_nodes: 192,
                max_pulses: 2,
                max_regions: 64,
                max_edge_visits: 4096,
                max_bytes: 1 << 20,
            },
        )?);
        let visual = Arc::new(PreparedLightning::new(
            graph,
            pulses,
            scene::window()?,
            RefinementConfig {
                depth: 2,
                seed,
                ..Default::default()
            },
            LightningStyle {
                radius_cm: 0.65,
                exposure_a2_s: 500.0,
                surface_gain_cm2: 128.0,
                ..Default::default()
            },
            LightningLimits::default(),
        )?);
        let end = restrike.onset_time_us + (restrike.integration_duration_s * 1e6).ceil() as u64;
        let exposure = ExposureBank::prepare(&visual, primary.onset_time_us..end)?;
        let mut graph_csv = String::from("node,parent,x_m,y_m,z_m,birth_us\n");
        for node in graph.nodes() {
            writeln!(
                graph_csv,
                "{},{},{:.17},{:.17},{:.17},{}",
                node.id.0,
                node.parent.map_or_else(String::new, |id| id.0.to_string()),
                node.position_m[0],
                node.position_m[1],
                node.position_m[2],
                node.birth_time_us
            )?;
        }
        Ok(Self {
            visual,
            sound,
            exposure,
            graph_csv,
            pulse_onsets_us: [primary.onset_time_us, restrike.onset_time_us],
            branch_points,
            growth_ms,
            transport: None,
            physical_validation: attachment.clone(),
            attachment,
            mode,
            accepted_record,
            persistent_key,
            source_seed: seed,
        })
    }
}
