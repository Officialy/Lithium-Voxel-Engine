//! One field-grown physical event feeds both the acoustic map and visual exposure.

use crate::{
    Result,
    audio::{CLAPS, ROLLS},
    exposure::ExposureBank,
    scene,
};
use lithium_atmosphere::lightning::{
    laboratory::{DipoleConfig, DipoleDischarge},
    pulse::{HeidlerConfig, HeidlerPulse},
    refinement::RefinementConfig,
    thunder::mapping::{MappedThunder, MappingConfig, MappingLimits, SourcePalette},
};
use lithium_render::cm_lightning::{LightningLimits, LightningStyle, PreparedLightning};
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
}

impl StormEvent {
    /// Called on the common background work pool before creating a frame owner.
    pub fn prepare(seed: u64) -> Result<Self> {
        let start = Instant::now();
        let discharge = DipoleDischarge::generate(DipoleConfig::centimetre(seed))?;
        let growth_ms = start.elapsed().as_secs_f64() * 1000.0;
        let primary = discharge.pulse(30_000.0)?;
        let mut restrike = primary;
        restrike.pulse_id = 2;
        restrike.onset_time_us += 40_000;
        restrike.envelope = HeidlerPulse::new(HeidlerConfig {
            peak_current_a: 18_000.0,
            ..primary.envelope.config()
        })?;
        let pulses = [primary, restrike];
        let sound = Arc::new(MappedThunder::prepare(
            discharge.graph(),
            &pulses,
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
            discharge.graph(),
            &pulses,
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
        for node in discharge.graph().nodes() {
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
            branch_points: discharge.branch_points(),
            growth_ms,
        })
    }
}
