//! Analytic homogeneous-medium transport in scene-linear RGB.

use thiserror::Error;

/// Invalid medium inputs or non-representable radiance.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum TransportError {
    /// Coefficients or radiance must be finite and nonnegative.
    #[error("{0} must be finite and nonnegative")]
    InvalidCoefficient(&'static str),
    /// Transmittance represents a fraction of incident radiance.
    #[error("transmittance must be finite and between zero and one")]
    InvalidTransmittance,
    /// A segment cannot have a negative or unbounded length.
    #[error("segment length must be finite and nonnegative metres")]
    InvalidDistance,
    /// Finite inputs can still produce radiance outside f64's range.
    #[error("integrated radiance exceeds the numerical range")]
    NumericalOverflow,
}

/// Constant extinction (1/m) and emitted/in-scattered source radiance per metre.
#[derive(Clone, Copy, Debug)]
pub struct HomogeneousMedium {
    extinction_per_m: [f64; 3],
    source_per_m: [f64; 3],
}

impl HomogeneousMedium {
    /// Construct a validated medium; source includes any already-evaluated lighting.
    pub fn new(extinction_per_m: [f64; 3], source_per_m: [f64; 3]) -> Result<Self, TransportError> {
        validate_nonnegative(extinction_per_m, "extinction")?;
        validate_nonnegative(source_per_m, "source")?;
        Ok(Self {
            extinction_per_m,
            source_per_m,
        })
    }

    /// Integrate a finite segment, including the exact zero-extinction limit.
    pub fn integrate(self, distance_m: f64) -> Result<MediumSegment, TransportError> {
        if !distance_m.is_finite() || distance_m < 0.0 {
            return Err(TransportError::InvalidDistance);
        }
        let mut radiance = [0.0; 3];
        let mut transmittance = [1.0; 3];
        for c in 0..3 {
            let sigma = self.extinction_per_m[c];
            let tau = sigma * distance_m;
            transmittance[c] = (-tau).exp();
            let integral = if sigma == 0.0 || tau == 0.0 {
                distance_m
            } else {
                -(-tau).exp_m1() / sigma
            };
            radiance[c] = self.source_per_m[c] * integral;
        }
        if radiance.iter().any(|value| !value.is_finite()) {
            return Err(TransportError::NumericalOverflow);
        }
        MediumSegment::new(radiance, transmittance)
    }
}

/// Integrated source radiance and RGB transmittance over one ordered interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediumSegment {
    radiance: [f64; 3],
    transmittance: [f64; 3],
}

impl MediumSegment {
    /// Validate the scene-linear transport contract at an adapter boundary.
    pub fn new(radiance: [f64; 3], transmittance: [f64; 3]) -> Result<Self, TransportError> {
        validate_nonnegative(radiance, "radiance")?;
        if transmittance
            .iter()
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        {
            return Err(TransportError::InvalidTransmittance);
        }
        Ok(Self {
            radiance,
            transmittance,
        })
    }

    /// The empty interval contributes no light and transmits all incident light.
    pub const fn identity() -> Self {
        Self {
            radiance: [0.0; 3],
            transmittance: [1.0; 3],
        }
    }

    /// Source radiance toward the interval's near endpoint.
    pub const fn radiance(self) -> [f64; 3] {
        self.radiance
    }

    /// Fraction of far-end radiance reaching the near endpoint.
    pub const fn transmittance(self) -> [f64; 3] {
        self.transmittance
    }

    /// Compose this near interval with a farther interval; order is significant.
    pub fn then(self, far: Self) -> Result<Self, TransportError> {
        let radiance =
            std::array::from_fn(|c| self.radiance[c] + self.transmittance[c] * far.radiance[c]);
        if radiance.iter().any(|value| !value.is_finite()) {
            return Err(TransportError::NumericalOverflow);
        }
        Self::new(
            radiance,
            std::array::from_fn(|c| self.transmittance[c] * far.transmittance[c]),
        )
    }
}

fn validate_nonnegative(values: [f64; 3], name: &'static str) -> Result<(), TransportError> {
    if values.iter().any(|v| !v.is_finite() || *v < 0.0) {
        Err(TransportError::InvalidCoefficient(name))
    } else {
        Ok(())
    }
}
