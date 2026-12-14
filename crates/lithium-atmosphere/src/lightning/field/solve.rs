use super::{Boundary, FieldError, FieldGrid, SolveConfig, SolveReport};

impl FieldGrid {
    /// Warm-start a bounded weighted-Jacobi solve and report its actual residual.
    ///
    /// Each sweep relaxes air nodes from the previous field, then sets the
    /// floating potential from the new external neighbours and its charge.
    /// The residual includes both Poisson and the voltage-equivalent charge
    /// constraint. Reaching `max_iterations` returns `converged: false`.
    /// The residual pass keeps each free-node stencil target in the existing
    /// scratch buffer for the next relaxation. A solve refreshes these targets
    /// before use, including after source or boundary edits. No extra buffer is
    /// allocated. Work and index refresh happen on the caller's worker thread.
    pub fn solve(&mut self, config: SolveConfig) -> Result<SolveReport, FieldError> {
        if !config.tolerance_v.is_finite() || config.tolerance_v <= 0.0 {
            return Err(FieldError::InvalidConfig(
                "residual tolerance must be finite and positive",
            ));
        }
        self.refresh_floating_indices()?;
        if self.floating_indices.is_empty() && self.floating_target_c != 0.0 {
            return Err(FieldError::MissingFloatingConductor);
        }
        let face_count = self.floating_face_count();
        let mut report = self.report(0, face_count, config.tolerance_v)?;
        while !report.converged && report.iterations < config.max_iterations {
            for i in 0..self.potential.len() {
                self.scratch[i] = match self.boundary[i] {
                    Boundary::Free => {
                        let desired = self.scratch[i];
                        finite(self.potential[i] / 3.0 + desired * (2.0 / 3.0))?
                    }
                    Boundary::FixedPotential(v) => v,
                    Boundary::FloatingConductor => self.floating_potential_v,
                };
            }
            if face_count != 0 {
                let floating = self.floating_target(&self.scratch, face_count)?;
                for &i in &self.floating_indices {
                    self.scratch[i] = floating;
                }
                self.floating_potential_v = floating;
            }
            std::mem::swap(&mut self.potential, &mut self.scratch);
            report = self.report(report.iterations + 1, face_count, config.tolerance_v)?;
        }
        Ok(report)
    }

    fn free_target(&self, i: usize, values: &[f64]) -> Result<f64, FieldError> {
        let neighbors = self.interior_neighbors(i);
        let mean = neighbors.into_iter().map(|j| values[j] / 6.0).sum::<f64>();
        finite(mean + (self.charge[i] * self.source_scale) / 6.0)
    }

    fn floating_face_count(&self) -> usize {
        self.floating_indices
            .iter()
            .map(|&i| {
                self.interior_neighbors(i)
                    .into_iter()
                    .filter(|&j| self.boundary[j] != Boundary::FloatingConductor)
                    .count()
            })
            .sum()
    }

    fn floating_target(&self, values: &[f64], face_count: usize) -> Result<f64, FieldError> {
        let faces = face_count as f64;
        let mut mean = 0.0;
        for &i in &self.floating_indices {
            for j in self.interior_neighbors(i) {
                if self.boundary[j] != Boundary::FloatingConductor {
                    mean += values[j] / faces;
                }
            }
        }
        finite(mean + (self.floating_target_c / self.face_capacitance_f) / faces)
    }

    fn report(
        &mut self,
        iterations: usize,
        face_count: usize,
        tolerance_v: f64,
    ) -> Result<SolveReport, FieldError> {
        let mut residual_v: f64 = 0.0;
        for (i, &boundary) in self.boundary.iter().enumerate() {
            if boundary == Boundary::Free {
                let target = self.free_target(i, &self.potential)?;
                residual_v = residual_v.max(finite((self.potential[i] - target).abs())?);
                self.scratch[i] = target;
            }
        }
        let (floating_potential_v, floating_charge_c) = if face_count == 0 {
            (None, None)
        } else {
            let target_v = self.floating_target(&self.potential, face_count)?;
            residual_v = residual_v.max(finite((self.floating_potential_v - target_v).abs())?);
            let mut charge_c = 0.0;
            for &i in &self.floating_indices {
                for j in self.interior_neighbors(i) {
                    if self.boundary[j] != Boundary::FloatingConductor {
                        charge_c +=
                            (self.potential[i] - self.potential[j]) * self.face_capacitance_f;
                    }
                }
            }
            (Some(self.floating_potential_v), Some(finite(charge_c)?))
        };
        Ok(SolveReport {
            iterations,
            residual_v,
            converged: residual_v <= tolerance_v,
            floating_potential_v,
            floating_charge_c,
        })
    }
}

fn finite(value: f64) -> Result<f64, FieldError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(FieldError::NumericalOverflow)
    }
}
