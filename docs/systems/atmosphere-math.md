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

`SequentialGrowth` defaults to six-neighbour candidates around the existing
conductor. Cubic26 additionally samples face/body diagonals. For polarity $s\in\{-1,+1\}$, spacing $h$, threshold $E_b$ and
exponent $\eta>0$:

$$
D_i=\max\left(s\frac{V_{\rm channel}-\phi_i}{\ell_i}-E_b,0\right),
\qquad w_i=(D_i/E_{\rm ref})^\eta.
$$

Here $\ell_i=h$ for axial neighbours and is $\sqrt{2}h$ or $\sqrt{3}h$ for
diagonals. The six-neighbour path retains its original arithmetic order. The
Poisson stencil remains six-point; richer growth directions do not make it
rotationally invariant.

Positive leaders follow decreasing potential; negative leaders follow
increasing potential. Positive weights are evaluated in log space and
normalized after subtracting their maximum, avoiding overflow in the
selection distribution. A SplitMix64 stream supplies a reproducible integer
random sequence. Floating-point solves/logarithms can still vary across
architectures; accepted topology is the replay authority.

Only candidates with exactly one occupied neighbour in the selected direction
set are accepted. This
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
Constrained growth classifies all driven candidates before the RNG draw; unknown,
unbound or exhausted work refuses the whole selection. A physical surface endpoint
can differ from the prescribed field cell. `Attached` requires the subsequent
full-graph solve to converge; an unconverged contact is a retained receipt only.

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

### 4.1. Continuous presentation refinement

`RefinedChannel` leaves the accepted graph immutable. For physical edge
$e=(p,n)$ of chord length $L_e$, its cubic Hermite backbone has exact endpoints
$x_p,x_n$ and derivatives $L_e\tau t_p,L_e\tau t_n$, with
$0\leq\tau\leq1$. Each non-root node tangent is the normalized incoming chord;
the root uses the current edge direction. Tangents depend only on immutable
ancestors, so appending children cannot change existing edge curves. Scaled
normalization avoids reciprocal overflow for tiny/subnormal finite chords.
Adjacent edge derivatives match with respect to physical macro distance at
non-root junctions. The sampled polylines themselves are only $C^0$.

At refinement depth $d$, each edge has $2^d$ segments. Interior samples at
$u=i/2^d$ use seeded transverse bubbles for levels $k=0,\ldots,d-1$:

$$
x_e(u)=H_e(u)+\sum_{k=0}^{d-1}L_e\rho\delta^k
B(\operatorname{frac}(2^k u))\,v_{e,k,\lfloor2^k u\rfloor},
\qquad B(q)=16q^2(1-q)^2.
$$

The transverse frame is determined by the least-aligned coordinate axis;
hashed coefficient vectors have norm at most one. Their identity uses the
detail seed, child node serial, level and interval. The permitted roughness
is $0\leq\rho\leq0.25$, decay $0\leq\delta<1$, and depth at most ten.
The analytic detail displacement from the Hermite backbone is bounded by
$L_e\rho\sum_{k=0}^{d-1}\delta^k$. This excludes backbone excursion and numerical
roundoff; it is not a collision bound. Only finite-depth continuity is claimed.

Integer dyadic interval addressing skips exactly zero higher-level bubbles at
old knots. Old points therefore evaluate the same nonzero terms in the same
order at finer LOD, retaining exact positions on the same platform. Interior
IDs reduce the dyadic fraction to an odd numerator, keyed by edge; endpoints
retain `NodeId`. Complete edge blocks ordered by child serial are an exact
prefix after graph appends at a fixed depth.

Physical coordinates and birth times remain separate from sampled visual length:

$$
s_e(u)=s_p+uL_e,\qquad
t_e(i)=t_p+\left\lfloor\frac{(t_n-t_p)i}{2^d}\right\rfloor.
$$

The timestamp product uses `u128` before conversion to `u64`. Visual length is
the sum of sampled Euclidean segment lengths; it changes with LOD and is never
the source measure or pulse delay coordinate. A pulse rooted at another graph
node uses its own endpoint distances from `distances_from`, interpolated along
the edge, including edges where distance decreases in parent-to-child order.
Physical interval measure is $L_e\Delta u$, so refining presentation alone does
not add physical length, pulse energy or acoustic patches.

The result preflights $E2^d$ segments, $E(2^d+1)$ points and buffer bytes with
checked arithmetic, uses fallible reservations and checks actual capacities.
Finite arithmetic may collapse adjacent visual samples; consumers must tolerate
zero-length presentation segments. Arbitrary turns may overshoot or cross.
No displaced point is validated against the field or world geometry.

Code: `src/lightning/refinement.rs`; tests: `tests/refinement.rs` cover endpoints,
shared identities, exact nested detail, append prefixes, seed separation,
full-span timestamps, physical-measure conservation and resource rejection.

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

The equations in this section describe the current Rust reference, whose R02
capture failed the user's listening test. Numerical validity is not perceptual
acceptance. The separate [R03 audition](../atmosphere/thunder-audition-r03.md)
explores different source constructions without replacing these contracts.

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
artistic engineering approximations. A derivative-of-cubic-B-spline random
lattice provides repeatable, smooth band-pass texture. For local phase $q$,
four seeded lattice values use derivative weights
$[-(1-q)^2/2,\;3q^2/2-2q,\;-3q^2/2+q+1/2,\;q^2/2]$.
Their zero sum rejects a constant lattice input. Dividing the weighted noise
by twice the weight-vector norm normalizes phase-dependent variance. Value and
first derivative match at lattice boundaries, without streaming filter state.
This is a soft spectral rolloff, not ideal brick-wall band limiting.

With attack $a$, support $T$, rise $r=(1-e^{-u/a})^2$ and
end envelope $f=(1-u/T)^2$, the sustained body is
$R=rf\,e^{-3u/T}$ and short crack is $C=rf\,e^{-u/(12a)}$.
A seeded onset scale $b\in[0.8,1.2]$ sets $z=u/(ab)$ and
$S=z^2(1-z/3)e^{-z}f$. The three components are:

$$
[\,0.85R N_{240},\quad 0.60R N_{960},\quad
0.55S+(0.22R+0.55C)N_{3840}\,].
$$

The subscripts are lattice rates per second, not exact frequency cutoffs or
centre frequencies. Squared endpoint envelopes join silence with zero slope.
Independent source seeds vary the onset width while coherent split patches
keep the same waveform. Very short allowed attacks can still alias at a
chosen sample rate; a production host needs an oversampling/resampling policy.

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
Source regressions check lattice value/slope continuity, zero-slope joins to
silence and limited sub-20 Hz energy for four default one-patch captures.
These are signal properties, not proof of perceptual realism.

## 7. Bounds and verification

### Prepared B source and fixed-listener playback

The preferred B source now has a separate implementation under
`src/lightning/thunder/{source,prepared}/`. The source is an attributed
Apache-2.0 adaptation, not the analytic R02 kernel described in section 6.
[R04](../atmosphere/thunder-prepared-r04.md) records provenance and comparison
evidence. The selected source preserves its native 22,050 Hz float synthesis,
soft-knee limiter, truncating signed PCM16 conversion and division by 32768.
It does not claim more source precision or calibrated acoustic pressure.

For output rate `F` and native rate `F0`, reduce `U=F/gcd(F,F0)` and
`D=F0/gcd(F,F0)`. The original worker resampler uses a centered odd FIR with
`H=10*max(U,D)`, cutoff `1/max(U,D)` relative to Nyquist, and a Kaiser window of
beta 5. Its sinc/window coefficients are normalized to sum to `U`. Output frame
`m` is the sum `x[k] * h[H + m*D - k*U]` over valid input/kernel indices; values
beyond either finite input boundary are zero. The output length is
`ceil(N*U/D)`. Coefficients and accumulation use binary64, followed by one
binary32 store. Native-rate preparation transfers the original sample vector.
Integer phase addressing avoids accumulated streaming phase error. Supported
rates are 22.05, 44.1, 48 and 96 kHz; the largest kernel is 12,801 coefficients.

An emission has integer time `t_us`, range `r`, gain `g` and immutable source
key. To preserve integer event time before adding floating geometric travel,
compute `n=t_us*F`, then arrival frame
`J=floor(n/1_000_000) + ceil((n mod 1_000_000)/1_000_000 + r*F/c)`.
The computed travel/fractional term must be finite and at most `2^40` frames;
all integer multiplication/addition and final support arithmetic are checked.
Rounding upward contributes less than one output-frame quantization. Source
support starts at `J`; no travel-time zero buffer is allocated.

Let `d` be the unit vector toward the source and `right` the normalized
listener-right vector. Set `pan=clamp(dot(d,right),-1,1)`, with zero pan for
coincident positions. Regularized pressure gain is `p=g*near/max(r,near)` and
left/right gains are `p*sqrt((1-pan)/2)` and `p*sqrt((1+pan)/2)`. These gains
remain fixed throughout this prepared event. The renderer adds sample `i-J`
only when it lies in the stored source support, in stable descriptor order.
Consequently arbitrary output block partitioning preserves the floating-point
addition sequence per frame. Overflow of the requested frame interval is
rejected before any output sample changes.

Optional authored distance coloring is bypassed for `r<=near`. Otherwise its
cutoff is `f=clamp(base*near/r,80,0.45*F)` Hz. Worker preparation applies the
one-pole recurrence `y=x+a*(y_previous-x)`, `a=exp(-2*pi*f/F)`, starting at zero.
The filter receives `ceil(tail_seconds*F)` additional zero-input samples,
where enabled tails are in `[0.05,2]` seconds. The minimum tail covers more than
25 decay constants at the minimum cutoff; the final sample is set to exact
zero. This color rule is not a physical atmospheric absorption law, reflection
model or changing-listener filter. Filtered copies are owned by the event;
unfiltered samples are borrowed from the immutable bank.

Every native-source vector capacity is charged cumulatively, with no credits
when temporaries drop: `A=sum(capacity_j*sizeof(T_j))`. All requests are checked
before fallible reservation and actual capacities are checked afterward. Random
event loops charge a shared work allowance, including terminating attempts;
exhaustion returns an error instead of a shortened source. These limits bound
work/storage, not elapsed time on a contended worker.

Bank preparation validates every key, duplicates, source count and complete
minimum retained size before synthesis. Sequential preparation has conservative
payload/struct bound `bank_byte_limit + source_allocation_limit + 128 KiB`.
That is 80.125 MiB at defaults; it excludes allocator metadata, fixed stack and
static tables. The event similarly preflights every descriptor and complete
filtered-copy requirement before allocation, counting actual retained capacity.
Its byte report excludes borrowed bank storage. A host must additionally account
for concurrent banks/events and owners awaiting retirement.

`render_add` borrows its immutable plan and caller-owned output. It does not
allocate, deallocate, initialize source filters, advance random streams or change
ownership. The debug allocator test checks both allocation and deallocation.
Native source and whole-capture parity checks establish preservation of B;
they do not establish realism of arbitrary new events. The R05 reference below
adds physical source derivation and a supplied epoch/lifecycle model. Moving
reception paths, device-clock acquisition, asynchronous publication and final
limiting remain host contracts.

### Physical spatial source quadrature

For each pulse, integrate the base envelope once over its explicit finite source
window: `Q = integral(I0(t)^2 dt)`. Reroot the immutable physical tree at the
pulse origin. If a vertex has outward degree `d`, each outward edge receives
incoming current share divided by `d`. This conserves the imposed current split;
it does not solve branch impedances or a plasma circuit. A pulse can only be
applied after every supplied graph node exists.
Pulses contribute separate `I²` integrals; cross terms from overlapping current
envelopes are absent from this heating proxy.

For an edge of length `L`, let `s0` be its near-end graph distance, `a` its
current fraction, and `lambda` the MTLE current attenuation length. With
`k=2/lambda` and `x=k*L`, its heating proxy is
`H = Q*a^2*exp(-k*s0)*(1-exp(-x))/k`, in A² s m. Its attenuation-weighted
offset from the near end is `mu=1/k-L/expm1(x)`. The centroid lies at fraction
`mu/L` along the physical edge and has mean graph distance `s0+mu`.

For `x<0.001`, avoid cancellation by evaluating the length-normalized integral
as `1-x/2+x²/6-x³/24+x⁴/120` and the normalized first moment as
`1/2-x/12+x³/720-x⁵/30240`. Otherwise the integral uses `expm1`; for `x>50`,
the centroid uses its saturated `lambda/2` limit. Ratios are formed before
multiplication where that avoids overflow. Underflow of negligible attenuation
can yield a zero contribution. Tests compare against independent dense
quadrature and exercise extremely small/large positive attenuation lengths.

An edge is assigned wholly to `floor(centroid/cell_size)` in each local axis.
The mapper admits edges no longer than the configured cell size and exports
contributing endpoint bounds. Within a `(pulse_id, cell)` region it sums `H`
and forms heating-weighted position and graph-distance means. Incremental
weighted means avoid multiplying large coordinates by large heating values.
Cells are emitted in lexicographic order within ascending pulse serials.
Heating before and after grouping agrees up to summation roundoff. Physical
edge resampling and waveform interference are not invariant under grouping;
visual refinement is independent because only the macro graph is consumed.

The representative emission time is
`onset_us + ceil(1_000_000*mean_distance/current_front_speed)`, checked against
the 128-second event-relative limit. This is a point-source approximation of
an extended region, not a guarantee of the earliest wavefront from every part
of that region. A stable hash of configured seed, pulse ID and cell selects an
existing palette key; the mean-distance threshold chooses clap versus roll.

Pressure gain is `pressure_scale*sqrt(H)/sqrt(reference_H)`. Forming the two
square roots separately avoids an unnecessarily overflowing intermediate ratio.
The fixed reference is not recomputed per event. Each binary32 output gain must
be in `[0,16]`, and their sum must fit the configured pressure allowance; failure
rejects the entire map. No automatic gain normalization occurs. Scaling an
admitted base current by `b` scales heating by `b²` and pressure by `abs(b)`
up to numerical rounding. Zero current/share yields no source measure.

Worker preparation has bounded `O(nodes*pulses*max_regions)` lookup work plus
at most eight separately bounded pulse integrals. Node state, region scratch
and output capacities are admitted and charged cumulatively. Fixed stack,
allocator bookkeeping and borrowed graph/palette storage are excluded from
the reported preparation bound. Defaults/hard ceilings are on the system page.

### Integer epoch, mixing order and retained completion

For epoch `(T0_us,D0,F)`, define `delta=T_us-T0_us` and
`D=D0+ceil(delta*F/1_000_000)`. The implementation uses unsigned `u128`
magnitude for `abs(delta)*F`; a negative difference subtracts the floor of its
magnitude. Thus it does not lose microseconds beyond binary64 integer precision.
The supported rates cap multiplication far below `u128` overflow, and final
conversion/addition/subtraction must fit `u64`. Epoch quantization contributes
less than one frame separately from prepared-event geometric arrival rounding.

Event-relative intervals are checked before offsetting them by `D`. An event
whose first nonzero-gain arrival precedes the timeline cursor is rejected
without taking its owner. Empty/silent events are immediately completed but
still retain their owner. Admission orders slots by stable event ID, keeping
each frame's addition order unchanged across insertion and block partitions.

A callback must start at the cursor and fit the configured frame count and
checked end address. All possible range errors are rejected before writes.
Intersecting absolute intervals are translated to nonnegative event-relative
intervals; because those intervals are already contained in admitted absolute
support, the delegated renderer cannot overflow. Completion is tested against
the exclusive end at the next cursor. An empty callback is a no-op.

Retained bytes are `sizeof(timeline) + capacity(slots)*sizeof(slot)` plus each
event's reported bytes minus its inline event owner, already counted in the
slot. Pending, active and completed slots remain charged until control-side
reclamation. Banks and unadmitted worker events have separate lifetimes/budgets.
No owner moves or drops in rendering. A debug allocator guard verifies both
allocation and deallocation through borrowed/filtered completion and errors.
The model does not establish a cross-thread publication or device-reset protocol.

### Transferable engine ownership and moving presentation

The borrowed timeline above remains a reference. The engine voice adds a
separate bounded owner protocol. An admission reserves an event ID, slot and
byte charge before publication. That reservation survives queued, active and
retired states until the control endpoint acknowledges completion. The callback
moves an owner only into its preallocated slots or retirement ring. It performs
no last-reference decrement or PCM deallocation during rendering. Canonical
mix order remains ascending event ID and original component order.

The worker computes a motion target from the event's dry source descriptors,
explicit listener and complete material transfer. For distance `d`, reference
radius `d0`, normalized right vector `r` and source direction `n`, pressure gain
is `g = source_gain * min(1,d0/d) * material_pressure_gain`; pan is `p=dot(n,r)`
(clamped to ±1), with stereo gains `g*sqrt((1-p)/2)` and `g*sqrt((1+p)/2)`.
Arrival uses the same upward frame quantization as fixed-listener playback.

A callback update ramps each stereo gain and one-pole coefficient linearly from
its value at the update frame to its new value, over the admitted integer frame
count. The filter recurrence is `y[n]=(1-a[n])*x[n]+a[n]*y[n-1]`, with
`a=exp(-2*pi*fc/F)`. Coefficients remain finite in `[0,1)`. Each active component
keeps its source arrival/cursor; updates do not seek an already playing sample.
A pending arrival may change, and a newly past arrival skips its elapsed prefix
with a bounded fade. The 50 ms tail is at least 25 time constants at the 80 Hz
minimum cutoff. There is no Doppler resampling in this tier.

### Complete material-path transfer

`TreeSnapshot::material_path` uses exact crossing comparisons to select each
half-open uniform block or finest-cell interval. Physical lengths are measured
in binary64 and accumulated in `lengths_m[material]`. A complete path requires
known geometry throughout; partial sums from missing/budget results are not
returned as a complete acoustic result. Uniform solid cubes can be skipped
because their entire interval has one material, just like uniform air cubes.

For material `m`, path length `l_m` and authored pressure transmission `T_m,b`
through one metre, the band transfer is:

\[
T_b=\exp\left(\sum_m l_m\log T_{m,b}\right).
\]

Zero transmission gives complete attenuation in that band. The current callback
uses `T_low` as broadband gain and fits one pole to high/low amplitude ratio
`r=T_high/T_low` at 4 kHz. For `0<r<1`,
`fc=4000/sqrt(1/r^2-1)`, clamped to the supported cutoff interval; ratio one
means no material filter. Air/distance and material cutoffs combine by taking
the smaller cutoff. The mid band remains diagnostic metadata, not a third
callback filter. This is an authored direct-path approximation.

Endpoint conversion first rounds local metres to nearest Q12 centimetre ticks,
then adds the integer world anchor. Maximum rounding error per axis is half a
Q12 tick, about 1.22 micrometres. The exact ray's ownership is defined by these
represented endpoints. Full registry, scene, snapshot and profile identity must
travel with a result and invalidate any cache when changed.

### GPU frame exposure

The visual adapter caches physical edge arclength at its midpoint and rerooted
outward branch-current share. For frame interval `[t0,t1)` and pulse `p`, the
edge exposure is the MTLE integral of squared current on that interval divided
by an authored positive exposure scale. Integer pulse onset is subtracted before
conversion to seconds. Pulse contributions add independently; their overlapping
current cross terms are omitted. The visual integral samples the physical edge
midpoint and must not be confused with the mapper's analytic spatial integral.

Refined segment lengths never determine that electrical exposure. The analytic
channel composite compares its closest visible segment position to exact voxel
hit depth; the underlying Q12 trace remains the geometry authority. A separate
unshadowed surface-light proxy uses signed entry faces and an authored scale.
Neither exposure scale nor RGB values are calibrated emitted power. Pending,
exhausted and invalid pixels preserve the base RGBA and status/face output.

### R07 cumulative exposure approximation

The direct quadrature above remains the reference implemented by
`PreparedLightning::write_exposure`. The
[R07 storm viewer](../atmosphere/storm-viewer-r07.md) prepares an `ExposureBank`
on a Background worker before entering its frame loop. Runtime frames use that
table rather than repeating pulse quadrature.

Let `[a,b)` be the supplied event-relative support, starting at the earliest
pulse onset and ending at the final finite pulse integration end. Knots are
`t_j = min(a + j*100, b)` in integer microseconds. For physical edge `e`, the
worker evaluates the reference exposure `E_e,j` on each complete knot interval
and accumulates its binary32 result into binary64 cumulative values:

\[
C_{e,0}=0,\qquad C_{e,j+1}=C_{e,j}+E_{e,j}.
\]

Inside a knot interval, runtime evaluation uses

\[
\widehat C_e(t)=C_{e,j}
 +\frac{t-t_j}{t_{j+1}-t_j}(C_{e,j+1}-C_{e,j}),\qquad
\widehat E_e([u,v))=\max(0,\widehat C_e(v)-\widehat C_e(u)).
\]

The final interval uses its actual width if shorter than 100 microseconds.
Cumulative lookup clamps to zero before `a` and to the total after `b`; empty
and wholly out-of-support intervals yield zero. The GPU exposure is rounded to
binary32 after subtraction. Complete bins retain their integrated energy up to
floating-point accumulation/output rounding. Linear interpolation redistributes
that energy inside a bin and can shift it by at most 100 microseconds. It cannot
create light before the earliest onset because the grid begins there.

This is a time-redistribution bound, not a small uniform amplitude or relative
error guarantee. A partially covered bin can differ by up to that bin's energy;
for a frame spanning several bins, interpolation affects only its boundary
bins. Comparisons with fresh direct quadrature also include the reference
integrator's numerical error and floating-point rounding. The tests compare
complete bins, actual 60 Hz intervals and sub-bin exposure against that direct
reference. The 8 MiB admission includes cumulative storage and simultaneous
worker scratch; runtime lookup uses caller-owned edge storage without allocation.

The host derives `u` and `v` by subtracting the shared scheduled device frame
from the observed rendered-sample counter, then taking
`floor(delta_frames*1_000_000/sample_rate)` with checked integer arithmetic.
Exposure cursor updates commit only after successful image submission. The
hidden-window and long-gap policy deliberately skips old intervals, as defined
in the R07 contract. These addresses do not compensate for DAC latency or
display scanout.

### Reused electrical stencil targets

The weighted-Jacobi arithmetic and residual from sections 2–3 are unchanged.
The residual pass stores each free-node target in the existing scratch vector.
The next sweep uses that target for the relaxation, overwrites fixed/floating
entries, applies the floating constraint and swaps buffers. Its subsequent
residual pass refreshes all targets. A new solve always starts with a residual
pass, so a charge or boundary edit cannot reuse a stale target. The optimization
removes a duplicate stencil evaluation without an extra vector or reordered
floating-point additions. The R06 release comparison checks full graph/source
CSVs, PCM bytes and non-timing diagnostics across three seeds.

### Common reference bounds

Field dimensions, cell products, scale factors and finite values are checked
before allocation/use. Graph growth is bounded by node count, finite domain and
caller solve budget. Visual refinement checks depth, segment count and retained
bytes before generating points. Pulse quadrature has a fixed maximum evaluation count.
Thunder plans count vector capacity, not merely active length, against their
byte cap. They do not own the caller's output buffer or enforce a global
multi-event resource pool.

Run `cargo test -p lithium-atmosphere --all-targets`, then repository gates in
`scripts/check.sh`. Executed results and pending integration tasks belong in
[the session handoff](../atmosphere-next-steps.md). The numerical tests do not
establish GPU performance, audio callback deadlines, plasma fidelity or
perceptual equivalence to recorded lightning/thunder.

## R08 normalized GPU field and transport approximations

The separate GPU field prototype normalizes by a finite voltage scale $S$ which
bounds the magnitudes of stored potentials, source voltages $\rho h^2/\epsilon$
and floating target voltage $Q/(\epsilon h)$. It executes the same weighted-Jacobi
and one-group floating-conductor updates in f32 on values divided by $S$.
Readback multiplies by $S$ and checks the original SI stencil, prescribed boundary
error, equipotential condition and surface-flux charge in binary64. Every checked
intermediate and aggregate must remain finite before a convergence flag is set.
The reported input quantization is distinct from residual or solution error.
CPU growth remains authoritative; a converged f32 residual alone does not prove
identical stochastic candidate selection.

The flash transport tier uses the density

$$
\rho_c(x)=\max(0,1-\lVert(x-c)/r\rVert^2)^2.
$$

Every canonical physical edge belongs to one fixed point-emitter bin. A bin's
power is the sum of its per-edge frame exposures, and its location is derived
from physical edge endpoints independently of visual subdivision. Exact Q12 rays
supply voxel visibility at surface points and grid-cell centres. Incoming cloud
extinction uses bounded midpoint samples. Camera integration samples the retained
irradiance with centre-aligned trilinear weights, reads at most eight cells per
step and ORs uncertainty only from positive-weight corners. Visibility between
grid centres is therefore a declared spatial approximation.

For step length $d$, local extinction $\sigma=\sigma_t\rho_c$, albedo $a$ and
cached incoming light $E$, the implemented isotropic single-scattering term is
proportional to $T a E(1-e^{-\sigma d})/(4\pi)$, with $T$ the accumulated camera
transmittance. Authored gain/exposure units are not calibrated radiometry. This
flash-only overlay does not attenuate the existing background/plasma image and
does not model multiple scattering. Zero exposure bypasses transport and preserves
baseline bytes. The [transport contract](../cm-storm-transport.md) records the
exact wire layouts, budgets, cache invalidation and oracle tolerance.

## Application preview timing and approximate transport

At voice cursor F and sample rate R, the presentation time is floor(10⁶ F / R)
microseconds. Admission adds 250 ms lead. The first two opportunities bypass
weather. Subsequent opportunities follow the deterministic 15 ± 2 s schedule.
The leader becomes visible at graph initiation, interpolating each refined
segment from its birth interval. Both sound and light use the same graph.
Two current onsets are separated by 92 ms. The second has 0.48 initial
current share. At age t seconds in [0,0.4), each visual envelope is
12 exp(−t/0.078) (1−t/0.4), scaled by its share. Direction points to the
gain-squared weighted mean of the direct emissions. The star rotation w lanes
carry that direction scaled by the sum of the display envelopes.

The renderer projects chords after camera subtraction and homogeneous clipping.
Viewport coordinates use two 16-bit lanes each over [−0.5,1.5]. Endpoint
distances are quantised upwards to decimetres with 6553.5 m saturation.
A reciprocal interpolation of distance estimates visibility against primary
depth. Sky pixels use cloud transmission with an authored 14% residual.
A narrow core and broader corona take the maximum at overlapping pieces.
Subtree size controls relative strength. The 64 screen rectangles reject
groups of 12 before detailed pixel testing. The composite handles fast
transients after reconstruction to avoid retaining the eight-phase cloud grid.

Surface alpha transports the instantaneous cosine-weighted shadow response
above one. A secondary ray towards the centroid determines visibility.
The water response includes an approximate reflection lobe. A small fill
proportional to existing indirect luminance estimates diffuse lighting.
This is directional illumination with an indirect proxy. It does not solve
radiance transport along every branch. The direct denoiser preserves current
alpha independently from RGB history. A subsequent temporal upscaler may
still affect the final image.

For each audio band b, transmitted amplitude is the product of material
coefficients raised to occupied distance in metres. Direct pressure combines
bands with weights 0.44, 0.42 and 0.14. Static thickness uses the cell exit at
the trace LOD. Rotated objects use one cell per hit. A 32-layer limit closes
the direct path. Exhausted DDA traversal mutes it. Four candidate detours
around a blocked edge require two clear legs. The best remaining pressure
uses the larger of the transmitted amplitude and 10^(−Maekawa_dB/20).
Six axial probes within 8 m reduce the cutoff on enclosed, obstructed paths.
The 48 m local limit and coarse unloaded-as-air clipmap fallback apply.

A diffuse reflection point B is found by an axial ray from listener L.
A virtual source along LB at distance |L−B| + |B−S| delays the loudest
source S by the extra propagation length. Its initial gain multiplier is
0.21 sqrt(1−mid-band absorption) / (1 + |L−B|/24). Up to two points and
virtual distances are fixed on admission. Subsequent listener updates
check the local return leg. This approximates early echoes without a
moving specular solution or reverberant wave simulation.

The application maps both pulses together. If their summed source pressure
exceeds the mapping limit of 4, retry with a common pressure multiplier of
1/2, 1/4, 1/8 or 1/16. Reject on further overflow. This preserves relative
stroke gains. Reflections are added separately after mapping.
