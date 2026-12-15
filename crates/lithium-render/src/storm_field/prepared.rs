use super::*;
use lithium_atmosphere::lightning::field::{Boundary, FieldConfig, FieldGrid};

/// Immutable normalized upload plus original SI values for independent checking.
pub struct PreparedField {
    pub(super) config: FieldConfig,
    pub(super) nodes: Vec<FieldNode>,
    pub(super) initial: Vec<f32>,
    pub(super) faces: Vec<u32>,
    pub(super) boundaries: Vec<Boundary>,
    pub(super) sources: Vec<f64>,
    pub(super) scale_v: f64,
    pub(super) target_c: f64,
    pub(super) quantization_v: f64,
    pub(super) params: FieldParams,
    pub(super) limits: FieldGpuLimits,
    pub(super) gpu_bytes: usize,
}

impl PreparedField {
    /// Snapshot a CPU problem without changing it or treating it as converged.
    pub fn new(field: &FieldGrid, limits: FieldGpuLimits) -> Result<Self, FieldGpuError> {
        let config = field.config();
        let count: usize = config.dimensions.iter().product();
        if count > limits.cells.min(MAX_GPU_FIELD_CELLS) || limits.sweeps > MAX_GPU_FIELD_SWEEPS {
            return Err(FieldGpuError::Admission("cell or sweep cap"));
        }
        let source_factor = config.spacing_m.powi(2) / config.permittivity_f_per_m;
        let capacitance = config.spacing_m * config.permittivity_f_per_m;
        let target_c = field.floating_charge_target_c();
        let target_v = target_c / capacitance;
        let mut potentials = Vec::with_capacity(count);
        let mut boundaries = Vec::with_capacity(count);
        let mut sources = Vec::with_capacity(count);
        let mut scale_v = target_v.abs().max(1.0);
        let [nx, ny, _] = config.dimensions;
        for i in 0..count {
            let cell = [i % nx, (i / nx) % ny, i / (nx * ny)];
            let potential = field.potential_v(cell)?;
            let source = field.charge_density_c_per_m3(cell)? * source_factor;
            let boundary = field.boundary(cell)?;
            if !potential.is_finite() || !source.is_finite() || !target_v.is_finite() {
                return Err(FieldGpuError::NonFinite);
            }
            scale_v = scale_v.max(potential.abs()).max(source.abs());
            if let Boundary::FixedPotential(v) = boundary {
                scale_v = scale_v.max(v.abs());
            }
            potentials.push(potential);
            boundaries.push(boundary);
            sources.push(source);
        }
        let mut faces = Vec::new();
        for i in 0..count {
            if boundaries[i] == Boundary::FloatingConductor {
                for j in neighbors(i, config.dimensions) {
                    if boundaries[j] != Boundary::FloatingConductor {
                        faces.push(j as u32);
                    }
                }
            }
        }
        if faces.is_empty() && target_c != 0.0 {
            return Err(FieldGpuError::Admission(
                "charged floating conductor has no external faces",
            ));
        }
        let gpu_bytes = 48 + count * (16 + 4 * 3) + faces.len().max(1) * 4 + 4;
        if gpu_bytes > limits.gpu_bytes {
            return Err(FieldGpuError::Admission("retained GPU byte cap"));
        }
        let mut quantization_v: f64 = 0.0;
        let mut convert = |v: f64| {
            let normalized = (v / scale_v) as f32;
            quantization_v = quantization_v.max((f64::from(normalized) * scale_v - v).abs());
            normalized
        };
        let initial = potentials.into_iter().map(&mut convert).collect();
        let nodes = boundaries
            .iter()
            .zip(&sources)
            .map(|(&b, &source)| {
                let (kind, fixed) = match b {
                    Boundary::Free => (0, 0.0),
                    Boundary::FixedPotential(v) => (1, convert(v)),
                    Boundary::FloatingConductor => (2, 0.0),
                };
                FieldNode {
                    kind,
                    fixed,
                    source: convert(source),
                    padding: 0,
                }
            })
            .collect();
        let target = convert(target_v);
        let [nx, ny, nz] = config.dimensions.map(|n| n as u32);
        let params = FieldParams {
            dimensions_count: [nx, ny, nz, count as u32],
            faces_padding: [faces.len() as u32, 0, 0, 0],
            target_padding: [target, 0.0, 0.0, 0.0],
        };
        Ok(Self {
            config,
            nodes,
            initial,
            faces,
            boundaries,
            sources,
            scale_v,
            target_c,
            quantization_v,
            params,
            limits,
            gpu_bytes,
        })
    }

    /// Total admitted nodes, including fixed outer faces.
    pub fn cells(&self) -> usize {
        self.nodes.len()
    }
    /// Retained GPU buffer bytes, including readback; pipeline/driver overhead is excluded.
    pub fn gpu_bytes(&self) -> usize {
        self.gpu_bytes
    }
    /// Original physical voltage scale used for f32 normalization.
    pub fn voltage_scale_v(&self) -> f64 {
        self.scale_v
    }

    pub(super) fn verify(
        &self,
        values: &[f64],
        sweeps: usize,
        tolerance_v: f64,
    ) -> Result<FieldGpuReport, FieldGpuError> {
        if values.len() != self.cells() || values.iter().any(|v| !v.is_finite()) {
            return Err(FieldGpuError::NonFinite);
        }
        let mut residual: f64 = 0.0;
        let mut boundary_error: f64 = 0.0;
        let mut floating = None;
        for (i, &boundary) in self.boundaries.iter().enumerate() {
            match boundary {
                Boundary::Free => {
                    let target = finite(
                        neighbors(i, self.config.dimensions)
                            .iter()
                            .map(|&j| values[j] / 6.0)
                            .sum::<f64>()
                            + self.sources[i] / 6.0,
                    )?;
                    residual = residual.max(finite((values[i] - target).abs())?);
                }
                Boundary::FixedPotential(v) => {
                    boundary_error = boundary_error.max(finite((values[i] - v).abs())?);
                }
                Boundary::FloatingConductor => {
                    floating = Some(values[i]);
                }
            }
        }
        let capacitance = self.config.spacing_m * self.config.permittivity_f_per_m;
        let charge = floating
            .map(|v| {
                self.faces.iter().try_fold(0.0, |total, &i| {
                    let difference = finite(v - values[i as usize])?;
                    let face_charge = finite(difference * capacitance)?;
                    finite(total + face_charge)
                })
            })
            .transpose()?;
        if let Some(v) = floating {
            let n = self.faces.len() as f64;
            let desired = finite(
                self.faces
                    .iter()
                    .map(|&i| values[i as usize] / n)
                    .sum::<f64>()
                    + (self.target_c / capacitance) / n,
            )?;
            residual = residual.max(finite((v - desired).abs())?);
            for (i, b) in self.boundaries.iter().enumerate() {
                if *b == Boundary::FloatingConductor {
                    residual = residual.max(finite((values[i] - v).abs())?);
                }
            }
        }
        residual = residual.max(boundary_error);
        let charge_error = charge
            .map(|q| finite((q - self.target_c).abs()))
            .transpose()?;
        Ok(FieldGpuReport {
            sweeps,
            residual_v: residual,
            converged: residual <= tolerance_v,
            boundary_error_v: boundary_error,
            input_quantization_v: self.quantization_v,
            floating_charge_c: charge,
            floating_charge_error_c: charge_error,
        })
    }
}

fn finite(value: f64) -> Result<f64, FieldGpuError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(FieldGpuError::NonFinite)
    }
}

pub(super) fn neighbors(i: usize, [nx, ny, _]: [usize; 3]) -> [usize; 6] {
    [i - 1, i + 1, i - nx, i + nx, i - nx * ny, i + nx * ny]
}
