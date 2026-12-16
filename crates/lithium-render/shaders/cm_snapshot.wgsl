// Immutable centimetre snapshot lookup. Rust format twin: cm_gpu.rs.
// cm_scale::wgsl_constants() is prepended by the shared source composer.
// This buffer is independent of GpuWorld and legacy common.wgsl.

// Rust twins: cm_gpu::SNAPSHOT_MAGIC and HEADER_WORDS. The selected
// cm_window module fixes the version and root bound together.
const CM_GPU_MAGIC: u32 = 0x434d3634u;
const CM_HEADER_WORDS: u32 = 16u;

// Rust twins: cm_gpu::CmStatus discriminants.
const CM_MISS: u32 = 0u;
const CM_HIT: u32 = 1u;
const CM_PENDING: u32 = 2u;
const CM_BUDGET: u32 = 3u;
const CM_INVALID_SNAPSHOT: u32 = 4u;
const CM_INVALID_RAY: u32 = 5u;

// Pipeline specialization for Q12Traversal::LastLeaf. All other pipelines
// start each lookup at the root.
override CM_REUSE_LAST_LEAF: bool = false;

@group(0) @binding(0) var<storage, read> cm_words: array<u32>;

// Header words, all offsets in u32 words:
// 0 magic, 1 version, 2 total, 3 root_count, 4..6 region_dims,
// 7 nodes_base, 8 node_count, 9 children_base, 10 child_count,
// 11 leaves_base, 12 leaf_count, 13 payload_base, 14 payload_words,
// 15 reserved zero. Roots begin immediately after this header.
fn cm_snapshot_valid() -> bool {
    let total = arrayLength(&cm_words);
    if total < CM_HEADER_WORDS {
        return false;
    }
    if cm_words[0] != CM_GPU_MAGIC || cm_words[1] != CM_GPU_VERSION || cm_words[2] != total || cm_words[15] != 0u {
        return false;
    }
    let dims = vec3<u32>(cm_words[4], cm_words[5], cm_words[6]);
    if any(dims < vec3<u32>(1u)) || any(dims > vec3<u32>(CM_ROOT_LIMIT)) {
        return false;
    }
    let roots = dims.x * dims.y * dims.z;
    if cm_words[3] != roots {
        return false;
    }
    var cursor = CM_HEADER_WORDS;
    if roots > total - cursor {
        return false;
    }
    cursor += roots;
    if cm_words[7] != cursor || cm_words[8] > (total - cursor) / 4u {
        return false;
    }
    cursor += cm_words[8] * 4u;
    if cm_words[9] != cursor || cm_words[10] > total - cursor {
        return false;
    }
    cursor += cm_words[10];
    if cm_words[11] != cursor || cm_words[12] > (total - cursor) / 2u {
        return false;
    }
    cursor += cm_words[12] * 2u;
    return cm_words[13] == cursor && cm_words[14] == total - cursor;
}

// Call only after cm_snapshot_valid bounds the dimensions.
fn cm_snapshot_extent() -> vec3<i32> {
    let dims = vec3<u32>(cm_words[4], cm_words[5], cm_words[6]);
    return vec3<i32>(dims) * i32(CM_REGION_EDGE);
}

fn cm_inside(cell: vec3<i32>) -> bool {
    return all(cell >= vec3<i32>(0)) && all(cell < cm_snapshot_extent());
}

// The caller has proved that byte_offset belongs to this bounded record.
fn cm_leaf_byte(record_base: u32, byte_offset: u32) -> u32 {
    return (cm_words[record_base + byte_offset / 4u] >> ((byte_offset & 3u) * 8u)) & 255u;
}

// Return (status, material). Every addressed descriptor/record is checked.
// This validates structure, not canonical shortest-codec selection.
fn cm_leaf_material(leaf_index: u32, cell_index: u32) -> vec2<u32> {
    if leaf_index >= cm_words[12] || cell_index >= CM_LEAF_CELLS {
        return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
    }
    let descriptor = cm_words[11] + leaf_index * 2u;
    let payload_offset = cm_words[descriptor];
    let byte_len = cm_words[descriptor + 1u];
    if byte_len < 4u || byte_len > 516u || (byte_len & 3u) != 0u {
        return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
    }
    let word_len = byte_len / 4u;
    if payload_offset > cm_words[14] {
        return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
    }
    if word_len > cm_words[14] - payload_offset {
        return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
    }
    let record = cm_words[13] + payload_offset;
    let header = cm_words[record];
    if (header & 255u) != 1u {
        return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
    }
    // Rust twins: cm_leaf::LeafCodec and its little-endian V1 aux field.
    let codec = (header >> 8u) & 255u;
    let auxiliary = header >> 16u;
    if codec == 0u {
        if byte_len != 4u || auxiliary > 255u {
            return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
        }
        return vec2<u32>(CM_HIT, auxiliary);
    }
    if codec >= 1u && codec <= 3u {
        var bits = 0u;
        if codec == 1u && auxiliary == 2u {
            bits = 1u;
        } else if codec == 2u && auxiliary >= 3u && auxiliary <= 4u {
            bits = 2u;
        } else if codec == 3u && auxiliary >= 5u && auxiliary <= 16u {
            bits = 4u;
        } else {
            return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
        }
        let palette_bytes = (auxiliary + 3u) & ~3u;
        let selectors = 4u + palette_bytes;
        if byte_len != selectors + CM_LEAF_CELLS * bits / 8u {
            return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
        }
        var previous = 0u;
        for (var i = 0u; i < palette_bytes; i += 1u) {
            let material = cm_leaf_byte(record, 4u + i);
            if i < auxiliary {
                if i != 0u && material <= previous {
                    return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
                }
                previous = material;
            } else if material != 0u {
                return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
            }
        }
        let bit = cell_index * bits;
        let code = (cm_leaf_byte(record, selectors + bit / 8u) >> (bit & 7u)) & ((1u << bits) - 1u);
        if code >= auxiliary {
            return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
        }
        return vec2<u32>(CM_HIT, cm_leaf_byte(record, 4u + code));
    }
    if codec == 4u {
        if auxiliary != 0u || byte_len != 4u + CM_LEAF_CELLS {
            return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
        }
        return vec2<u32>(CM_HIT, cm_leaf_byte(record, 4u + cell_index));
    }
    if codec == 5u {
        if auxiliary == 0u || auxiliary >= CM_LEAF_CELLS || byte_len != 8u + auxiliary * 4u {
            return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
        }
        let default_word = cm_words[record + 1u];
        if (default_word >> 8u) != 0u {
            return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
        }
        let default_material = default_word & 255u;
        var material = default_material;
        var previous = 0u;
        // The validated byte length bounds this scan to at most 127 entries.
        // Checking order prevents a malformed sparse list hiding a hit.
        for (var i = 0u; i < auxiliary; i += 1u) {
            let entry = cm_words[record + 2u + i];
            let index = entry & 65535u;
            let value = (entry >> 16u) & 255u;
            if index >= CM_LEAF_CELLS || (entry >> 24u) != 0u || value == default_material {
                return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
            }
            if i != 0u && index <= previous {
                return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
            }
            previous = index;
            if index == cell_index {
                material = value;
            }
        }
        return vec2<u32>(CM_HIT, material);
    }
    return vec2<u32>(CM_INVALID_SNAPSHOT, 0u);
}

// A prefix never shifts by 32: bit is a checked index within one mask word.
fn cm_mask_prefix(bit: u32) -> u32 {
    if bit == 0u {
        return 0u;
    }
    return (1u << bit) - 1u;
}

// Shader-local lookup result; not a Rust-visible storage-buffer ABI.
struct CmBlock {
    status: u32,
    material: u32,
    origin: vec3<i32>,
    edge: i32,
    probes: u32,
    // A mixed leaf's tagged V1 reference is nonzero even for payload zero.
    leaf: u32,
}

fn cm_block_status(status: u32, cell: vec3<i32>, probes: u32) -> CmBlock {
    return CmBlock(status, 0u, cell, 1, probes, 0u);
}

// Root and child probes match cm_tree::TreeSnapshot::ray_block, including
// implicit default children. The caller validated the whole header once.
fn cm_lookup_block(cell: vec3<i32>, work: u32) -> CmBlock {
    return cm_lookup_from(cell, work, 0u);
}

// A nonzero reference must come from the preceding interval in this
// invocation and the same aligned leaf of this immutable upload.
fn cm_lookup_from(cell: vec3<i32>, work: u32, leaf: u32) -> CmBlock {
    if !cm_inside(cell) {
        return cm_block_status(CM_INVALID_RAY, cell, 0u);
    }
    if work == 0u {
        return cm_block_status(CM_BUDGET, cell, 0u);
    }
    var reference: u32;
    var origin: vec3<i32>;
    var edge = i32(CM_REGION_EDGE);
    var depth = 0u;
    var probes = 1u;
    if CM_REUSE_LAST_LEAF && leaf != 0u {
        // Work counts logical tree probes, including those served locally.
        probes += CM_REGION_DEPTH;
        if work < probes {
            return cm_block_status(CM_BUDGET, cell, work);
        }
        reference = leaf;
        depth = CM_REGION_DEPTH;
        edge = i32(CM_LEAF_EDGE);
        origin = cell & vec3<i32>(-edge);
    } else {
        let root_cell = vec3<u32>(cell) / CM_REGION_EDGE;
        let root_index = root_cell.x + cm_words[4] * (root_cell.y + cm_words[5] * root_cell.z);
        reference = cm_words[CM_HEADER_WORDS + root_index];
        origin = vec3<i32>(root_cell) * i32(CM_REGION_EDGE);
    }
    loop {
        // Rust twin: cm_gpu's high-two-bit reference tag and low30 payload.
        let tag = reference >> 30u;
        let payload = reference & 0x3fffffffu;
        if tag == 0u {
            if payload > 255u {
                return cm_block_status(CM_INVALID_SNAPSHOT, cell, probes);
            }
            return CmBlock(CM_HIT, payload, origin, edge, probes, 0u);
        }
        if tag == 3u {
            if payload != 0u || depth != 0u {
                return cm_block_status(CM_INVALID_SNAPSHOT, cell, probes);
            }
            return cm_block_status(CM_PENDING, cell, probes);
        }
        if tag == 2u {
            if depth != CM_REGION_DEPTH || edge != i32(CM_LEAF_EDGE) {
                return cm_block_status(CM_INVALID_SNAPSHOT, cell, probes);
            }
            let local = vec3<u32>(cell - origin);
            let index = local.x + CM_LEAF_EDGE * (local.y + CM_LEAF_EDGE * local.z);
            let decoded = cm_leaf_material(payload, index);
            return CmBlock(decoded.x, decoded.y, cell, 1, probes, reference);
        }
        if depth >= CM_REGION_DEPTH || payload >= cm_words[8] {
            return cm_block_status(CM_INVALID_SNAPSHOT, cell, probes);
        }
        // Branch: [first_child, exception_mask_lo, exception_mask_hi, default].
        let node = cm_words[7] + payload * 4u;
        let first_child = cm_words[node];
        let mask_lo = cm_words[node + 1u];
        let mask_hi = cm_words[node + 2u];
        let default_material = cm_words[node + 3u];
        let children = countOneBits(mask_lo) + countOneBits(mask_hi);
        if default_material > 255u || first_child > cm_words[10] {
            return cm_block_status(CM_INVALID_SNAPSHOT, cell, probes);
        }
        if children > cm_words[10] - first_child {
            return cm_block_status(CM_INVALID_SNAPSHOT, cell, probes);
        }
        edge /= i32(CM_TREE_FANOUT_AXIS);
        let child = vec3<u32>(cell - origin) / u32(edge);
        let child_index = child.x + CM_TREE_FANOUT_AXIS * (child.y + CM_TREE_FANOUT_AXIS * child.z);
        origin += vec3<i32>(child) * edge;
        depth += 1u;
        if probes == work {
            return cm_block_status(CM_BUDGET, cell, probes);
        }
        probes += 1u;
        let bit = child_index & 31u;
        let mask = select(mask_lo, mask_hi, child_index >= 32u);
        if ((mask >> bit) & 1u) == 0u {
            return CmBlock(CM_HIT, default_material, origin, edge, probes, 0u);
        }
        var rank = countOneBits(mask & cm_mask_prefix(bit));
        if child_index >= 32u {
            rank += countOneBits(mask_lo);
        }
        reference = cm_words[cm_words[9] + first_child + rank];
    }
    return cm_block_status(CM_INVALID_SNAPSHOT, cell, probes);
}
