// Twin: storm_field.rs FieldNode (16 bytes) and FieldParams (48 bytes).
struct FieldNode { kind: u32, fixed: f32, source: f32, padding: u32 }
struct FieldParams { dimensions_count: vec4<u32>, faces_padding: vec4<u32>, target_padding: vec4<f32> }
@group(0) @binding(0) var<uniform> field: FieldParams;
@group(0) @binding(1) var<storage, read> nodes: array<FieldNode>;
@group(0) @binding(2) var<storage, read> before: array<f32>;
@group(0) @binding(3) var<storage, read_write> after: array<f32>;
@group(0) @binding(4) var<storage, read> faces: array<u32>;
@group(0) @binding(5) var<storage, read_write> floating_voltage: array<f32>;

@compute @workgroup_size(64)
fn relax(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= field.dimensions_count.w) { return; }
    let node = nodes[i];
    if (node.kind == 1u) { after[i] = node.fixed; return; }
    if (node.kind == 2u) { after[i] = before[i]; return; }
    let nx = field.dimensions_count.x;
    let plane = nx * field.dimensions_count.y;
    let desired = before[i-1u]/6.0 + before[i+1u]/6.0
        + before[i-nx]/6.0 + before[i+nx]/6.0
        + before[i-plane]/6.0 + before[i+plane]/6.0 + node.source/6.0;
    after[i] = before[i]/3.0 + desired*(2.0/3.0);
}

// Serial, bounded reduction of the single conductor's external faces. This
// deliberately small reference prototype uses neither f32 nor 64-bit atomics.
@compute @workgroup_size(1)
fn solve_floating() {
    let count = field.faces_padding.x;
    if (count == 0u) { return; }
    let divisor = f32(count);
    var value = field.target_padding.x / divisor;
    // Compensated summation limits cancellation in normalized potentials.
    var correction = 0.0;
    for (var i = 0u; i < count; i += 1u) {
        let term = after[faces[i]] / divisor - correction;
        let sum = value + term;
        correction = (sum - value) - term;
        value = sum;
    }
    floating_voltage[0] = value;
}

@compute @workgroup_size(64)
fn scatter_floating(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x < field.dimensions_count.w && nodes[id.x].kind == 2u) {
        after[id.x] = floating_voltage[0];
    }
}
