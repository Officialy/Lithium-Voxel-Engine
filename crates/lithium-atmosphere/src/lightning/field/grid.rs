use super::{Boundary, Cell, FieldConfig, FieldError, FieldGrid, MAX_REFERENCE_CELLS};

impl FieldGrid {
    /// Allocate a validated bounded grid with zero charge and grounded outer faces.
    pub fn new(config: FieldConfig) -> Result<Self, FieldError> {
        if config.dimensions.iter().any(|&n| n < 3) {
            return Err(FieldError::InvalidConfig(
                "each dimension must be at least 3",
            ));
        }
        let cells = config
            .dimensions
            .iter()
            .try_fold(1_usize, |n, &d| n.checked_mul(d))
            .ok_or(FieldError::CellBudgetExceeded)?;
        if cells > config.max_cells || cells > MAX_REFERENCE_CELLS {
            return Err(FieldError::CellBudgetExceeded);
        }
        if !config.spacing_m.is_finite() || config.spacing_m <= 0.0 {
            return Err(FieldError::InvalidConfig(
                "spacing must be finite and positive",
            ));
        }
        if !config.permittivity_f_per_m.is_finite() || config.permittivity_f_per_m <= 0.0 {
            return Err(FieldError::InvalidConfig(
                "permittivity must be finite and positive",
            ));
        }
        for (axis, &origin) in config.origin_m.iter().enumerate() {
            let end = origin + (config.dimensions[axis] - 1) as f64 * config.spacing_m;
            if !origin.is_finite() || !end.is_finite() {
                return Err(FieldError::InvalidConfig(
                    "grid positions must remain finite",
                ));
            }
        }
        let source_scale = config.spacing_m * config.spacing_m / config.permittivity_f_per_m;
        let face_capacitance_f = config.permittivity_f_per_m * config.spacing_m;
        if !source_scale.is_finite()
            || source_scale <= 0.0
            || !face_capacitance_f.is_finite()
            || face_capacitance_f <= 0.0
        {
            return Err(FieldError::InvalidConfig(
                "grid scales exceed representable range",
            ));
        }
        let mut grid = Self {
            config,
            potential: allocated(cells, 0.0)?,
            scratch: allocated(cells, 0.0)?,
            charge: allocated(cells, 0.0)?,
            boundary: allocated(cells, Boundary::Free)?,
            floating_indices: Vec::new(),
            floating_dirty: false,
            floating_target_c: 0.0,
            floating_potential_v: 0.0,
            source_scale,
            face_capacitance_f,
        };
        for i in 0..cells {
            if grid.is_outer(grid.cell_for_index(i)) {
                grid.boundary[i] = Boundary::FixedPotential(0.0);
            }
        }
        Ok(grid)
    }

    /// Validated placement, physical scales and allocation limit of this grid.
    pub fn config(&self) -> FieldConfig {
        self.config
    }

    /// Node counts, including all six outer faces.
    pub fn dimensions(&self) -> [usize; 3] {
        self.config.dimensions
    }

    /// Uniform centre-to-centre node distance in metres.
    pub fn spacing_m(&self) -> f64 {
        self.config.spacing_m
    }

    /// Current allocated vector storage, excluding the fixed-size owner itself.
    pub fn allocated_bytes(&self) -> usize {
        (self.potential.capacity() + self.scratch.capacity() + self.charge.capacity())
            * size_of::<f64>()
            + self.boundary.capacity() * size_of::<Boundary>()
            + self.floating_indices.capacity() * size_of::<usize>()
    }

    /// Position of a validated node in the event-local metre frame.
    pub fn position_m(&self, cell: Cell) -> Result<[f64; 3], FieldError> {
        self.index(cell)?;
        Ok(std::array::from_fn(|axis| {
            self.config.origin_m[axis] + cell[axis] as f64 * self.config.spacing_m
        }))
    }

    /// Read the most recent potential, which may be unconverged until solved.
    pub fn potential_v(&self, cell: Cell) -> Result<f64, FieldError> {
        Ok(self.potential[self.index(cell)?])
    }

    /// Authored volume charge density in C/m^3, dormant at conductor nodes.
    pub fn charge_density_c_per_m3(&self, cell: Cell) -> Result<f64, FieldError> {
        Ok(self.charge[self.index(cell)?])
    }

    /// Requested floating-conductor charge in coulombs, not its measured flux.
    pub fn floating_charge_target_c(&self) -> f64 {
        self.floating_target_c
    }

    /// Read a node's electrical boundary semantics.
    pub fn boundary(&self, cell: Cell) -> Result<Boundary, FieldError> {
        Ok(self.boundary[self.index(cell)?])
    }

    /// Iterate valid axis-adjacent cells in stable -x,+x,-y,+y,-z,+z order.
    pub fn neighbors6(&self, cell: Cell) -> Result<impl Iterator<Item = Cell> + use<>, FieldError> {
        self.index(cell)?;
        let mut neighbors = [None; 6];
        for axis in 0..3 {
            if cell[axis] > 0 {
                let mut neighbor = cell;
                neighbor[axis] -= 1;
                neighbors[2 * axis] = Some(neighbor);
            }
            if cell[axis] + 1 < self.config.dimensions[axis] {
                let mut neighbor = cell;
                neighbor[axis] += 1;
                neighbors[2 * axis + 1] = Some(neighbor);
            }
        }
        Ok(neighbors.into_iter().flatten())
    }

    /// Store a finite prescribed volume charge density in C/m^3.
    ///
    /// The source is dormant while the cell is fixed or floating. Changing
    /// boundary semantics does not implicitly alter this authored source.
    pub fn set_charge_density(&mut self, cell: Cell, rho: f64) -> Result<(), FieldError> {
        if !rho.is_finite() {
            return Err(FieldError::InvalidConfig("charge density must be finite"));
        }
        let i = self.index(cell)?;
        if !(rho * self.source_scale).is_finite() {
            return Err(FieldError::NumericalOverflow);
        }
        self.charge[i] = rho;
        Ok(())
    }

    /// Set electrical semantics; all outer faces must remain prescribed potential.
    pub fn set_boundary(&mut self, cell: Cell, boundary: Boundary) -> Result<(), FieldError> {
        let i = self.index(cell)?;
        if let Boundary::FixedPotential(v) = boundary {
            if !v.is_finite() {
                return Err(FieldError::InvalidConfig("fixed potential must be finite"));
            }
        } else if self.is_outer(cell) {
            return Err(FieldError::OuterBoundaryMustBeFixed(cell));
        }
        let was_floating = self.boundary[i] == Boundary::FloatingConductor;
        let is_floating = boundary == Boundary::FloatingConductor;
        self.floating_dirty |= was_floating != is_floating;
        self.boundary[i] = boundary;
        match boundary {
            Boundary::FixedPotential(v) => self.potential[i] = v,
            Boundary::FloatingConductor => self.potential[i] = self.floating_potential_v,
            Boundary::Free => {}
        }
        Ok(())
    }

    /// Set the finite total charge, in coulombs, of the single floating conductor.
    pub fn set_floating_charge_c(&mut self, charge_c: f64) -> Result<(), FieldError> {
        if !charge_c.is_finite() {
            return Err(FieldError::InvalidConfig("floating charge must be finite"));
        }
        if !(charge_c / self.face_capacitance_f).is_finite() {
            return Err(FieldError::NumericalOverflow);
        }
        self.floating_target_c = charge_c;
        Ok(())
    }

    pub(super) fn index(&self, cell: Cell) -> Result<usize, FieldError> {
        let [nx, ny, nz] = self.config.dimensions;
        let [x, y, z] = cell;
        if x >= nx || y >= ny || z >= nz {
            return Err(FieldError::OutOfBounds {
                cell,
                dimensions: [nx, ny, nz],
            });
        }
        Ok(x + nx * (y + ny * z))
    }

    pub(super) fn cell_for_index(&self, i: usize) -> Cell {
        let [nx, ny, _] = self.config.dimensions;
        [i % nx, (i / nx) % ny, i / (nx * ny)]
    }

    pub(super) fn is_outer(&self, cell: Cell) -> bool {
        (0..3).any(|axis| cell[axis] == 0 || cell[axis] + 1 == self.config.dimensions[axis])
    }

    pub(super) fn interior_neighbors(&self, i: usize) -> [usize; 6] {
        let [nx, ny, _] = self.config.dimensions;
        [i - 1, i + 1, i - nx, i + nx, i - nx * ny, i + nx * ny]
    }

    pub(super) fn refresh_floating_indices(&mut self) -> Result<(), FieldError> {
        if self.floating_dirty {
            self.floating_indices.clear();
            let count = self
                .boundary
                .iter()
                .filter(|&&b| b == Boundary::FloatingConductor)
                .count();
            self.floating_indices
                .try_reserve_exact(count)
                .map_err(|_| FieldError::AllocationFailed)?;
            self.floating_indices.extend(
                self.boundary
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &b)| (b == Boundary::FloatingConductor).then_some(i)),
            );
            self.floating_dirty = false;
        }
        Ok(())
    }
}

fn allocated<T: Clone>(count: usize, value: T) -> Result<Vec<T>, FieldError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| FieldError::AllocationFailed)?;
    values.resize(count, value);
    Ok(values)
}
