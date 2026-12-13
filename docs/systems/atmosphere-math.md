# Atmosphere reference mathematics

This page describes the implemented CPU models in
`crates/lithium-atmosphere`, not the whole
[R0.2 design](../atmosphere/specification-r0.2.md). The
[high-level page](atmosphere.md) covers ownership, execution and integration
limits. Inputs use metres and seconds except explicit integer-centimetre
anchors and microsecond event timestamps.

## 1. Homogeneous RGB transport

For extinction $\sigma_c\geq0$, constant source $j_c\geq0$ per metre and segment
length $d\geq0$, `HomogeneousMedium::integrate` evaluates each colour channel:

$$
T_c(d)=e^{-\sigma_c d},\qquad
L_c(d)=j_c\frac{1-e^{-\sigma_c d}}{\sigma_c}.
$$

The zero-extinction limit is $L_c=j_c d$ and $T_c=1$. `expm1` preserves small
optical depths; if the product underflows to zero, the distance limit is used.
An infinite optical-depth product from finite positive inputs has the valid
opaque limit $T_c=0$. Nonrepresentable output radiance is an error.

For a near interval followed by a far interval, `MediumSegment::then` uses:

$$
L=L_{\rm near}+T_{\rm near}L_{\rm far},\qquad
T=T_{\rm near}T_{\rm far}.
$$

The multiplication is component-wise. Intervals are ordered; swapping them
generally changes source radiance. Coefficients and input radiance must be
finite and nonnegative; transmittance must lie in $[0,1]$.

Code: `src/transport.rs`. Tests: `tests/transport.rs` include analytic
attenuation, zero extinction, interval partitioning, ordering and invalid input.

## 2. Poisson grid and residual

`FieldGrid` uses a node-centred, uniform-spacing grid with constant scalar
permittivity $\epsilon>0$. Node counts include the outer faces, so physical
span on an axis is $(N-1)h$. Linear indexing is x-fastest:

$$
i=x+N_x(y+N_yz).
$$

The continuum model and discrete free-node target are:

$$
\nabla^2\phi=-\rho/\epsilon,\qquad
\widehat\phi_i=\frac{1}{6}\left(\sum_{j\in N_6(i)}\phi_j+
\frac{\rho_i h^2}{\epsilon}\right).
$$

Positive volume charge therefore raises potential relative to grounded
boundaries. All outer nodes retain `FixedPotential`; internal nodes may also
be prescribed electrodes. `Boundary::Free` nodes use the source term. Charge
at other nodes is stored but dormant.

The reference uses weighted Jacobi with $\omega=2/3$:

$$
\phi_i^{k+1}=(1-\omega)\phi_i^k+\omega\widehat\phi_i^k.
$$

It reuses two potential buffers. `SolveReport::residual_v` is the maximum
voltage-equivalent stencil defect $|\phi_i-\widehat\phi_i|$, also including the
floating-conductor constraint below. It is not the raw Laplacian residual in
volts per square metre or a global solution-error estimate. Reaching
`max_iterations` returns an unconverged report, not a fabricated converged
solution. Zero permitted iterations only measures the current state.

Code: `src/lightning/field/`. Analytic tests recover a linear three-dimensional
potential and the one-free-node solution $\phi=\rho h^2/(6\epsilon)$.

## 3. Floating conductor

Every floating node belongs to one equipotential group.
For equal spacing and scalar permittivity, each channel-to-nonchannel face
has capacitance weight $w=\epsilon h$:

$$
Q=\epsilon h\sum_{f=1}^{F}(V-\phi_f),\qquad
V=\frac{1}{F}\sum_{f=1}^{F}\phi_f+\frac{Q_{\rm target}}{F\epsilon h}.
$$

After each free-node sweep, the solver evaluates this constraint from the new
external neighbour values and assigns $V$ to all floating nodes. Internal
faces between floating nodes do not contribute. The report contains the
resulting surface-flux charge and shared potential. The floating residual is
the absolute difference between the stored potential and the potential implied
by the same constraint.

A nonzero target without any floating nodes is rejected. Disconnected masks
would still share this one potential; the growth layer owns connectivity and
rejects a pre-existing floating mask before starting its event. This is an
equipotential approximation, not finite channel resistance or charge-separation
microphysics.

The independent superposition test performs two prescribed-channel solves:
the charged environment with channel potential zero, and an uncharged unit
channel influence field. If their surface charges are $Q_0$ and $Q_1$, then
$V=(Q_{\rm target}-Q_0)/Q_1$. The combined potential is compared across the
entire domain with the floating solve. This checks more than merely recomputing
the update formula.

## 4. Sequential branching and topology

`SequentialGrowth` samples six-neighbour candidates around the existing
conductor. For polarity $s\in\{-1,+1\}$, spacing $h$, threshold $E_b$ and
exponent $\eta>0$:

$$
D_i=\max\left(s\frac{V_{\rm channel}-\phi_i}{h}-E_b,0\right),
\qquad w_i=(D_i/E_{\rm ref})^\eta.
$$

Positive leaders follow decreasing potential; negative leaders follow
increasing potential. Positive weights are evaluated in log space and
normalized after subtracting their maximum, avoiding overflow in the
selection distribution. A SplitMix64 stream supplies a reproducible integer
random sequence. Floating-point solves/logarithms can still vary across
architectures; accepted topology is the replay authority.

Only candidates with exactly one occupied axis neighbour are accepted. This
prevents duplicate parent candidates and geometric conductor loops/mergers in
the tree reference. It also adds a declared grid-dependent growth restriction.
The initial neutral seed can grow either polarity in floating mode; subsequent
branches retain their polarity. Fixed-potential mode uses its configured sign.

Each accepted node has a birth timestamp based on the configured integer
microseconds per reference growth step. That parameter is not inferred leader
speed. Every selection requires a converged bounded field solve; zero driving
weights stall. Fixed domain boundaries are excluded unless their cells were
explicitly admitted as attachment targets. Attachment changes the owned
channel to the target potential and clears the floating-charge constraint.

`ChannelGraph` is an append-only connected tree. Parents exist before children,
edges have positive finite length and children cannot predate their parents.
`distances_from(origin)` computes graph arclength from the chosen pulse origin,
including travel back through ancestors and out along other branches. It does
not substitute straight-line distance or always root pulses at the initial seed.

Adding a node invalidates the preceding field solution. The solve report's
node count must match the graph before using its residual as a final-graph
diagnostic; `solve_current_field` performs that explicit solve.

Code: `src/lightning/{graph,growth}.rs`. Tests include rerooting, capacity,
polarity, stalled/nonconverged growth, reproducible accepted topology and
explicit attachment semantics.

## 5. Pulse envelopes and physical interval integrals

For $t>0$, `HeidlerPulse` uses:

$$
g(t)=\frac{(t/\tau_1)^n}{1+(t/\tau_1)^n}e^{-t/\tau_2},\qquad
I_0(t)=I_{\rm peak}\frac{g(t)}{\max g}.
$$

Nonpositive/nonfinite direct sample times return zero. The peak is found by
128 bounded bisection iterations in log time using:

$$
x(1+x^n)=n\tau_2/\tau_1,\qquad x=t_{\rm peak}/\tau_1.
$$

Construction accepts finite nonnegative peak current up to $10^9$ A, shape
constants between $10^{-12}$ and $10^3$ seconds, and $1\leq n\leq64$.
These are numerical input bounds, not a realistic-lightning preset range.
The waveform is evaluated in log space to avoid intermediate overflow.

`integral_current` and `integral_current_squared` use sixteen-point
Gauss-Legendre quadrature on bounded panels in
$u=\log(1+t/\min(\tau_1,\tau_2))$. The transformation resolves short pulses
inside long exposure intervals. At most 4,096 panels are admitted. The returned
units are A s and A² s respectively. Multiplying the latter by resistance per
metre would give a heating-per-length proxy; the crate does not supply that
resistance or an optical/acoustic conversion efficiency.

The graph-arclength MTLE extension is:

$$
I(s,t)=a\,e^{-s/\lambda}I_0(t-s/v),\qquad 0\leq a\leq1.
$$

Distance belongs to the particular pulse origin. A caller is responsible for
allocating branches consistently; `MtlePulse` does not solve a circuit or assign
branch shares. Its squared-current integral shifts the requested time interval
and multiplies the base integral by the squared attenuation/allocation factor.
Tests cover peak normalization, causality, extreme supported shapes,
propagation delay and interval partitioning across frame rates.

Code: `src/lightning/pulse.rs`.

## 6. Distributed procedural thunder

Each `AcousticPatch` is one physical quadrature contribution for one pulse.
It supplies a source position, integer-microsecond emission time, pressure
weight and procedural seed. Weights are linear pressure factors, not joules.
For a source at $\mathbf{x}_j$ and receiver at its current reception position:

$$
r_j=\|\mathbf{x}_{L}(t)-\mathbf{x}_j\|,\qquad
t_{a,j}=t_{e,j}+r_j/c,\qquad u_j=t-t_{a,j}.
$$

The kernel is zero for $u_j\leq0$ and beyond its finite support. The pressure
sample sums weighted low/mid/high source components with gains:

$$
G_j=\frac{r_0}{\max(r_j,r_0)},\qquad
A_{j,b}=e^{-\alpha_b r_j}.
$$

Here $r_0$ regularizes near-field pressure spreading and $\alpha_b$ is amplitude
absorption in nepers per metre. Source duration and shock/noise envelopes are
artistic engineering approximations. Smooth hashed noise provides repeatable
random-access texture; it is not an ideal brick-wall band-limited process.

The sample-time query uses the receiver's supplied position directly. It does
not freeze delay at flash time, but it also does not implement a production
moving-delay interpolator, refraction, reflection or diffraction. A fixed
listener capture uses the buffer-rendering helpers. Stereo sampling projects
the source direction onto a normalized listener-right vector and uses
equal-power left/right gains; it is not binaural HRTF rendering.

For coherent subdivision, divide a patch's pressure weight and retain its
position, emission time and seed. The corresponding test preserves pressure
exactly. Arbitrary independent random seeds or shifted patch positions change
the approximation and are not covered by that identity. Physical quadrature
refinement and measured-energy calibration remain separate tasks.

The example places one patch at each macro-edge midpoint. With edge length
$\Delta s_j$, midpoint arclength $s_j$ and branch allocation $a_j$, it uses
the propagated current from Section 5 to define:

$$
J_j=\int_0^{0.02\,{\rm s}} I(s_j,t)^2\,dt,\qquad
w_j=\frac{\Delta s_j}{1000\,{\rm m}}
\sqrt{\frac{J_j}{100000\,{\rm A^2\,s}}}.
$$

The reference scales are fixed engineering choices, not a fitted acoustic
efficiency. There is no per-event normalization of these weights. With the
same graph and pulse shape, doubling peak current quadruples $J_j$ and doubles
raw pressure; an example regression checks that relationship. Pulse shape,
attenuation and branch allocation also affect the integrated source strength.
The current waveform itself is not resampled into the audible procedural
kernel. Patch emission is the pulse epoch plus the midpoint propagation delay,
rounded to integer microseconds.

Each macro edge has its own procedural seed, so arbitrary electrical graph
subdivision does not preserve this example's sound. Visual refinement must
reuse the existing acoustic plan. The coherent patch-subdivision identity
above is a more restricted contract. A single final capture gain makes the
WAV convenient to hear; the report retains its raw peak, pressure-weight sum
and gain. Neither those values nor the normalized WAV establish physical SPL
or comparable absolute loudness between independently normalized captures.

Code: `src/lightning/thunder.rs`. Tests check arrival at configured sound speed,
finite support, reception-position delay, inverse-distance pressure scaling,
coherent subdivision, seeking, stereo direction and count/byte rejection.

## 7. Bounds and verification

Field dimensions, cell products, scale factors and finite values are checked
before allocation/use. Graph growth is bounded by node count, finite domain and
caller solve budget. Pulse quadrature has a fixed maximum evaluation count.
Thunder plans count vector capacity, not merely active length, against their
byte cap. They do not own the caller's output buffer or enforce a global
multi-event resource pool.

Run `cargo test -p lithium-atmosphere --all-targets`, then repository gates in
`scripts/check.sh`. Executed results and pending integration tasks belong in
[the session handoff](../atmosphere-next-steps.md). The numerical tests do not
establish GPU performance, audio callback deadlines, plasma fidelity or
perceptual equivalence to recorded lightning/thunder.
