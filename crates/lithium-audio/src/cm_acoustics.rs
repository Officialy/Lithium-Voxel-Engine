//! Worker-side direct thunder propagation through immutable centimetre geometry.
//!
//! Exact Q12 centimetre endpoints are rebased with integer arithmetic before any
//! floating conversion. Tree traversal integrates complete known material lengths
//! under a shared query/probe allowance. Missing geometry, unknown material
//! semantics and exhaustion are explicit unavailable results, never open paths.
//! The active legacy 16-cell/metre world is not substituted for this snapshot.

use lithium_atmosphere::lightning::thunder::motion::PathTransfer;
use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_ray::{ExactRay, MaterialPathUnavailable, RayOrigin};
use lithium_core::cm_scale::CM_PER_METER;
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::TreeSnapshot;
use thiserror::Error;

use crate::table::{DEFAULT_TRANSMISSION, SoundTable};

#[path = "cm_acoustics/cache.rs"]
mod cache;
pub use cache::{CmAcousticCache, CmAcousticCacheLimits, CmCachedAcousticPath};

/// Fractional centimetre resolution shared with the experimental Q12 camera.
pub const ACOUSTIC_TICKS_PER_CM: i64 = 4096;
const MAX_PATHS: usize = 64;
const MAX_TOTAL_PROBES: usize = 1_048_576;
const MAX_PROBES_PER_PATH: usize = 65_536;

/// A centimetre cell and exact dyadic subcell position, independent of an origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CmAcousticPoint {
    cell: WorldVoxel,
    fraction_q12: [u16; 3],
}

impl CmAcousticPoint {
    /// Validate subcell ticks in `[0,4096)` without converting global coordinates.
    pub fn new(cell: WorldVoxel, fraction_q12: [u16; 3]) -> Result<Self, CmAcousticError> {
        if fraction_q12
            .iter()
            .any(|&value| i64::from(value) >= ACOUSTIC_TICKS_PER_CM)
        {
            return Err(CmAcousticError::Coordinate);
        }
        Ok(Self { cell, fraction_q12 })
    }

    /// Quantize local metres once to the nearest 1/4096 cm, then add the i64 anchor.
    ///
    /// The local input is bounded to ±30 km per axis. Quantization error is at most
    /// half a tick per axis, about 1.22 micrometres. No large world float is formed;
    /// exact query ownership is then defined by the resulting Q12 point.
    pub fn from_local_metres(
        anchor_cm: [i64; 3],
        local_m: [f64; 3],
    ) -> Result<Self, CmAcousticError> {
        if local_m
            .iter()
            .any(|value| !value.is_finite() || value.abs() > 30_000.0)
        {
            return Err(CmAcousticError::Coordinate);
        }
        let anchor = WorldVoxel::new(anchor_cm).map_err(|_| CmAcousticError::Coordinate)?;
        let ticks = local_m
            .map(|value| (value * (CM_PER_METER * ACOUSTIC_TICKS_PER_CM) as f64).round() as i64);
        let cell = anchor
            .checked_offset(ticks.map(|value| value.div_euclid(ACOUSTIC_TICKS_PER_CM)))
            .map_err(|_| CmAcousticError::Coordinate)?;
        Self::new(
            cell,
            ticks.map(|value| value.rem_euclid(ACOUSTIC_TICKS_PER_CM) as u16),
        )
    }

    /// Integer cell; global geometry identity is never a floating-point position.
    pub fn cell(self) -> WorldVoxel {
        self.cell
    }

    /// Exact fractional centimetre ticks on each axis.
    pub fn fraction_q12(self) -> [u16; 3] {
        self.fraction_q12
    }

    /// Local metres after exact integer anchor subtraction.
    pub fn relative_metres(self, anchor_cm: [i64; 3]) -> Result<[f64; 3], CmAcousticError> {
        WorldVoxel::new(anchor_cm).map_err(|_| CmAcousticError::Coordinate)?;
        Ok(std::array::from_fn(|axis| {
            let ticks = (self.cell.cm()[axis] - anchor_cm[axis]) * ACOUSTIC_TICKS_PER_CM
                + i64::from(self.fraction_q12[axis]);
            ticks as f64 / (CM_PER_METER * ACOUSTIC_TICKS_PER_CM) as f64
        }))
    }

    fn origin(self) -> Result<RayOrigin, CmAcousticError> {
        RayOrigin::new(
            self.cell,
            self.fraction_q12
                .map(|value| f64::from(value) / ACOUSTIC_TICKS_PER_CM as f64),
        )
        .map_err(|_| CmAcousticError::Coordinate)
    }

    fn displacement_to(self, other: Self) -> [f64; 3] {
        std::array::from_fn(|axis| {
            let ticks = (other.cell.cm()[axis] - self.cell.cm()[axis]) * ACOUSTIC_TICKS_PER_CM
                + i64::from(other.fraction_q12[axis])
                - i64::from(self.fraction_q12[axis]);
            ticks as f64 / ACOUSTIC_TICKS_PER_CM as f64
        })
    }
}

/// Invalid host configuration; no query or audio update is published.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum CmAcousticError {
    /// Unsupported local range, global address or fractional coordinate.
    #[error("centimetre acoustic point is outside its coordinate contract")]
    Coordinate,
    /// Acoustic table and geometry use different material identities.
    #[error("centimetre acoustic material registry does not match the snapshot")]
    RegistryMismatch,
    /// Transmission must be finite in `[0,1]`, with low>=mid>=high.
    #[error("centimetre acoustic transmission bands are invalid")]
    Transmission,
    /// Material zero must remain explicitly unattenuating air.
    #[error("centimetre acoustic material zero is reserved for known air")]
    AirMaterial,
    /// A configured count exceeds an implementation admission ceiling.
    #[error("centimetre acoustic query budget is unsupported")]
    Budget,
    /// Profile version cannot advance without wrapping.
    #[error("centimetre acoustic profile revision overflow")]
    RevisionOverflow,
}

/// Fixed material table bound to one immutable registry identity.
///
/// Each row is pressure transmission through one metre at representative low,
/// mid and high bands. The host maps persisted material names to this registry's
/// byte IDs explicitly. Unbound non-air rows remain unavailable.
#[derive(Clone)]
pub struct CmAcousticTable {
    registry: RegistryKey,
    profile_revision: u64,
    transmission: [Option<[f64; 3]>; 256],
}

impl CmAcousticTable {
    /// Start with known air and no inferred semantics for non-air IDs.
    pub fn new(registry: RegistryKey) -> Self {
        let mut transmission = [None; 256];
        transmission[0] = Some([1.0; 3]);
        Self {
            registry,
            profile_revision: 0,
            transmission,
        }
    }

    /// Bind a material's authored per-metre pressure transfer; no heap allocation.
    /// Changed values advance the profile revision used by result/cache identities.
    pub fn set_material(&mut self, id: u8, transmission: [f64; 3]) -> Result<(), CmAcousticError> {
        if id == 0 && transmission != [1.0; 3] {
            return Err(CmAcousticError::AirMaterial);
        }
        if transmission
            .iter()
            .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
            || transmission[0] < transmission[1]
            || transmission[1] < transmission[2]
        {
            return Err(CmAcousticError::Transmission);
        }
        let row = &mut self.transmission[usize::from(id)];
        if *row != Some(transmission) {
            let revision = self
                .profile_revision
                .checked_add(1)
                .ok_or(CmAcousticError::RevisionOverflow)?;
            *row = Some(transmission);
            self.profile_revision = revision;
        }
        Ok(())
    }

    /// Resolve an explicitly mapped persisted material name from pack sound data.
    /// Missing named entries use the same declared defaults as the active engine.
    pub fn bind_named(
        &mut self,
        id: u8,
        name: &str,
        sounds: &SoundTable,
    ) -> Result<(), CmAcousticError> {
        let bands = sounds
            .material
            .get(name)
            .and_then(|row| row.transmission)
            .or(sounds.defaults.transmission)
            .unwrap_or(DEFAULT_TRANSMISSION);
        self.set_material(id, bands.map(f64::from))
    }

    /// Registry identity checked before tracing.
    pub fn registry(&self) -> RegistryKey {
        self.registry
    }

    /// Revision of this particular material profile; use with an owner identity.
    pub fn profile_revision(&self) -> u64 {
        self.profile_revision
    }

    /// Fixed inline retained size; this table owns no heap allocations.
    pub fn allocated_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Shared allowance for a finite group of worker queries.
///
/// Successful paths charge actual probes. Failed traversals conservatively charge
/// their entire granted allowance because no partial geometry report is exposed.
/// Query work is never performed by the callback.
#[derive(Clone, Copy, Debug)]
pub struct CmAcousticBudget {
    remaining_paths: usize,
    remaining_probes: usize,
    per_path_probes: usize,
    paths_used: usize,
    probes_charged: usize,
}

impl CmAcousticBudget {
    /// Admit at most 64 paths, 1,048,576 total probes and 65,536 probes per path.
    /// Zero allowances are valid and produce explicit unavailable results.
    pub fn new(
        paths: usize,
        total_probes: usize,
        per_path_probes: usize,
    ) -> Result<Self, CmAcousticError> {
        if paths > MAX_PATHS
            || total_probes > MAX_TOTAL_PROBES
            || per_path_probes > MAX_PROBES_PER_PATH
        {
            return Err(CmAcousticError::Budget);
        }
        Ok(Self {
            remaining_paths: paths,
            remaining_probes: total_probes,
            per_path_probes,
            paths_used: 0,
            probes_charged: 0,
        })
    }

    /// Number of path attempts admitted, including incomplete queries.
    pub fn paths_used(&self) -> usize {
        self.paths_used
    }

    /// Probes charged across complete and unavailable paths.
    pub fn probes_charged(&self) -> usize {
        self.probes_charged
    }

    fn reserve(&mut self) -> Result<usize, CmAcousticUnavailable> {
        if self.remaining_paths == 0 {
            return Err(CmAcousticUnavailable::BudgetExceeded);
        }
        self.remaining_paths -= 1;
        self.paths_used += 1;
        Ok(self.remaining_probes.min(self.per_path_probes))
    }

    fn charge(&mut self, probes: usize) {
        self.remaining_probes -= probes;
        self.probes_charged += probes;
    }
}

/// Result identity for invalidation when geometry, semantics or profiles change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CmAcousticIdentity {
    /// Host identity for this world and acoustic-table instance; never a pool ID.
    pub scene_id: u64,
    /// Immutable Tree64 snapshot revision.
    pub snapshot_revision: u64,
    /// Material-semantic key pinned by the snapshot and table.
    pub registry: RegistryKey,
    /// Monotonic authored acoustic profile revision within the scene.
    pub profile_revision: u64,
}

/// Complete direct-path transfer, suitable for an explicit moving-thunder update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CmAcousticPath {
    /// Source snapshot/profile identity for publication and cache invalidation.
    pub identity: CmAcousticIdentity,
    /// Full path length in physical metres.
    pub distance_m: f64,
    /// Approximate pressure transmission at low, mid and high reference bands.
    pub transmission: [f64; 3],
    /// Broadband low-band gain and one-pole high-band fit for this audio tier.
    pub transfer: PathTransfer,
    /// Root/child probes consumed by this complete geometric path.
    pub tree_probes: usize,
}

/// No complete transfer is available; hosts must retain/mute/retry explicitly.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum CmAcousticUnavailable {
    /// A required region was not materialized at this revision.
    #[error("centimetre acoustic path requires region {0:?}")]
    Pending(RegionKey),
    /// Shared path count or tree-probe allowance exhausted.
    #[error("centimetre acoustic query budget exhausted")]
    BudgetExceeded,
    /// A positive-length interval lies outside the geometry address domain.
    #[error("centimetre acoustic path exits the supported world")]
    OutsideWorld,
    /// Exact material ID has no explicitly bound acoustic semantics.
    #[error("centimetre acoustic material {0} has no bound profile")]
    UnmappedMaterial(u8),
}

/// Borrowed worker adapter; it never transfers tree snapshots to audio rendering.
pub struct CmAcousticQuery<'a> {
    snapshot: &'a TreeSnapshot,
    table: &'a CmAcousticTable,
    identity: CmAcousticIdentity,
}

/// Owned immutable query inputs for a bounded worker request.
///
/// Retention increments the snapshot's shared owner and copies the fixed material
/// table. It allocates no heap storage and preserves the complete scene identity.
/// Keep this owner on the host/worker side; an audio callback needs only transfers.
pub struct CmAcousticScene {
    snapshot: TreeSnapshot,
    table: CmAcousticTable,
    identity: CmAcousticIdentity,
}

impl CmAcousticScene {
    /// Borrow the exact snapshot, table and identity validated before retention.
    pub fn query(&self) -> CmAcousticQuery<'_> {
        CmAcousticQuery {
            snapshot: &self.snapshot,
            table: &self.table,
            identity: self.identity,
        }
    }

    /// Identity includes world, immutable geometry, registry and authored profile.
    pub fn identity(&self) -> CmAcousticIdentity {
        self.identity
    }
}

impl<'a> CmAcousticQuery<'a> {
    /// Check registry identity before any trace. `scene_id` distinguishes worlds
    /// and table replacements that can legitimately have equal revision numbers.
    pub fn new(
        scene_id: u64,
        snapshot: &'a TreeSnapshot,
        table: &'a CmAcousticTable,
    ) -> Result<Self, CmAcousticError> {
        if snapshot.registry() != table.registry {
            return Err(CmAcousticError::RegistryMismatch);
        }
        Ok(Self {
            snapshot,
            table,
            identity: CmAcousticIdentity {
                scene_id,
                snapshot_revision: snapshot.revision(),
                registry: snapshot.registry(),
                profile_revision: table.profile_revision,
            },
        })
    }

    /// Complete immutable query identity for host wake-up and cache invalidation.
    pub fn identity(&self) -> CmAcousticIdentity {
        self.identity
    }

    /// Retain immutable worker inputs without allocating or traversing geometry.
    pub fn retain(&self) -> CmAcousticScene {
        CmAcousticScene {
            snapshot: self.snapshot.clone(),
            table: self.table.clone(),
            identity: self.identity,
        }
    }

    /// Query an exact half-open listener-to-source segment under the shared budget.
    /// A zero-length path has no material intervals and an open transfer. For any
    /// positive length the entire path must be known, even beyond a solid barrier.
    pub fn trace(
        &self,
        listener: CmAcousticPoint,
        source: CmAcousticPoint,
        budget: &mut CmAcousticBudget,
    ) -> Result<CmAcousticPath, CmAcousticUnavailable> {
        let allowance = budget.reserve()?;
        self.trace_reserved(listener, source, budget, allowance)
    }

    fn trace_reserved(
        &self,
        listener: CmAcousticPoint,
        source: CmAcousticPoint,
        budget: &mut CmAcousticBudget,
        allowance: usize,
    ) -> Result<CmAcousticPath, CmAcousticUnavailable> {
        if listener == source {
            return Ok(CmAcousticPath {
                identity: self.identity,
                distance_m: 0.0,
                transmission: [1.0; 3],
                transfer: PathTransfer::default(),
                tree_probes: 0,
            });
        }
        let ray = ExactRay::segment(
            listener
                .origin()
                .expect("validated Q12 point has a valid exact origin"),
            listener.displacement_to(source),
        )
        .expect("distinct in-domain Q12 points define a finite nonzero segment");
        let path = match self.snapshot.material_path(&ray, allowance) {
            Ok(path) => {
                budget.charge(path.tree_probes);
                path
            }
            Err(error) => {
                budget.charge(allowance);
                return Err(match error {
                    MaterialPathUnavailable::Pending(key) => CmAcousticUnavailable::Pending(key),
                    MaterialPathUnavailable::BudgetExceeded => {
                        CmAcousticUnavailable::BudgetExceeded
                    }
                    MaterialPathUnavailable::OutsideWorld => CmAcousticUnavailable::OutsideWorld,
                });
            }
        };
        let mut optical_depth = [0.0; 3];
        for (material, &length) in path.lengths_m().iter().enumerate() {
            if length <= 0.0 {
                continue;
            }
            let bands = self.table.transmission[material]
                .ok_or(CmAcousticUnavailable::UnmappedMaterial(material as u8))?;
            for (depth, band) in optical_depth.iter_mut().zip(bands) {
                *depth += -band.ln() * length;
            }
        }
        let transmission = optical_depth.map(|depth: f64| (-depth).exp());
        let ratio = if transmission[0] == 0.0 {
            0.0
        } else {
            transmission[2] / transmission[0]
        };
        // The one-pole magnitude at 4 kHz is matched relative to the low band.
        // This authored approximation is not a multi-band wave solver.
        let lowpass_hz = if ratio >= 1.0 {
            None
        } else {
            let cutoff = if ratio <= 0.0 {
                80.0
            } else {
                4000.0 / (ratio.recip().powi(2) - 1.0).sqrt()
            };
            Some(cutoff.clamp(80.0, 96_000.0))
        };
        Ok(CmAcousticPath {
            identity: self.identity,
            distance_m: path.distance_m,
            transmission,
            transfer: PathTransfer {
                pressure_gain: transmission[0] as f32,
                lowpass_hz,
            },
            tree_probes: path.tree_probes,
        })
    }
}

#[cfg(test)]
#[path = "cm_acoustics_tests.rs"]
mod tests;
