//! The vendor LUT codec — a faithful Rust port of the factory kernel's
//! `zip_init` / `zip_decode` (static byte-level Huffman).
//!
//! Provenance: the algorithm was recovered from the factory kernel by
//! disassembly and **validated by emulating the actual kernel code under
//! Unicorn** — see `research/eink/VENDOR-LUT-CODEC.md` for the
//! instruction-level evidence and `tools/kernel-recover/zip_ref.py` for the
//! Python reference. The vectors in `tests` were produced by that reference
//! (encoder side) and round-trip-checked there before being pinned here.
//!
//! Port fidelity notes (each mirrors a pinned behaviour of the binary):
//!
//! * weights are compared **signed** (the kernel scans with signed `cmp`),
//! * equal weights resolve to the **lowest index** (strict `<` compares),
//! * node weights wrap at u32 (`add r1,r0,r1`, no saturation),
//! * pass `k` scans entries `0..n+k` — the node being built is excluded,
//! * decoding starts at entry 510 and consumes bits **MSB-first**,
//! * bit 0 → `child0`, bit 1 → `child1`; a node with `child0 == -1` is a
//!   leaf, and its *index* (0..=255) is the emitted byte.

/// Number of symbols (one byte alphabet).
pub const N_SYMBOLS: usize = 256;

/// The kernel's hardcoded decode root (`movw ip, #0x1fe`).
const ROOT: usize = 2 * N_SYMBOLS - 2;

/// One 16-byte table entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Node {
    pub weight: u32,
    pub parent: i32,
    pub child0: i32,
    pub child1: i32,
}

/// The 511-entry tree (2n−1 for n = 256).
#[derive(Debug, Clone)]
pub struct Tree {
    pub nodes: [Node; 2 * N_SYMBOLS - 1],
}

fn s32(x: u32) -> i32 {
    x as i32
}

/// Port of `zip_init(weights, 256)`.
///
/// # Panics
///
/// Panics if `weights` is shorter than [`N_SYMBOLS`] — the kernel always
/// passes exactly 256.
pub fn build_tree(weights: &[u32]) -> Tree {
    assert!(weights.len() >= N_SYMBOLS);
    let n = N_SYMBOLS;
    const TREE_LEN: usize = 2 * N_SYMBOLS - 1;
    let mut nodes: [Node; TREE_LEN] = [Node {
        weight: 0,
        parent: -1,
        child0: -1,
        child1: -1,
    }; TREE_LEN];
    for (i, node) in nodes.iter_mut().enumerate() {
        node.weight = if i < n { weights[i] } else { 0 };
    }

    for k in 0..n - 1 {
        let limit = n + k;
        // (weight, index) minima; sentinel weights are INT_MAX with index 0.
        let mut w1 = i32::MAX;
        let mut i1 = 0usize;
        let mut w2 = i32::MAX;
        let mut i2 = 0usize;
        for (i, entry) in nodes.iter().enumerate().take(limit) {
            let w = s32(entry.weight);
            let free = entry.parent == -1;
            if w < w1 && free {
                w2 = w1;
                i2 = i1;
                w1 = w;
                i1 = i;
            } else if w < w2 && free {
                w2 = w;
                i2 = i;
            }
        }
        let node = n + k;
        nodes[node].weight = nodes[i1].weight.wrapping_add(nodes[i2].weight);
        nodes[node].child0 = i1 as i32;
        nodes[node].child1 = i2 as i32;
        nodes[i1].parent = node as i32;
        nodes[i2].parent = node as i32;
    }
    Tree { nodes }
}

/// Decoding failure modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError {
    /// The stream ended mid-code.
    UnexpectedEof,
    /// `out_len` bytes were produced but the stream still has bits left is
    /// *not* an error for this port (the kernel's epilogue only re-checks
    /// that the last symbol is a leaf); this error is reserved for the
    /// opposite case — the stream ran out before `out_len` bytes.
    ShortStream,
}

/// Port of `zip_decode(dst, src, out_len)`: walks the tree MSB-first from
/// the root, appending one byte (the leaf index) per code to `out`.
///
/// # Panics
///
/// Panics if `tree` was not built by [`build_tree`] (root must be an
/// internal node).
pub fn decode(
    stream: &[u8],
    tree: &Tree,
    out_len: usize,
    out: &mut alloc::vec::Vec<u8>,
) -> Result<(), CodecError> {
    assert_ne!(tree.nodes[ROOT].child0, -1, "tree root is a leaf");
    let mut cursor = ROOT;
    let mut bitpos = 0u32;
    let mut bytepos = 0usize;
    while out.len() < out_len {
        let byte = *stream.get(bytepos).ok_or(CodecError::UnexpectedEof)?;
        let bit = (byte >> (7 - bitpos)) & 1;
        let next = if bit == 0 {
            tree.nodes[cursor].child0
        } else {
            tree.nodes[cursor].child1
        };
        if next < 0 {
            // Decode walked into a leaf slot from an internal node: cannot
            // happen for trees this builder produces (internal nodes always
            // have two children), but keep the kernel's leaf test exact.
        }
        let next = next as usize;
        if tree.nodes[next].child0 == -1 {
            // Leaf: emit the index, reset to the root mid-byte.
            out.push(next as u8);
            cursor = ROOT;
        } else {
            cursor = next;
        }
        bitpos += 1;
        if bitpos == 8 {
            bitpos = 0;
            bytepos += 1;
        }
    }
    Ok(())
}

/// The tree's canonical code for one symbol (reference-encoder helper,
/// used by tests to cross-check against the Python encoder).
pub fn code_for(tree: &Tree, symbol: usize) -> (u32, u32) {
    // Walk parent links leaf → root, collecting bits; then reverse.
    let mut bits = [(0u8, 0u32); 64];
    let mut len = 0;
    let mut cur = symbol as i32;
    while (cur as usize) != ROOT {
        let parent = tree.nodes[cur as usize].parent as usize;
        let is_child1 = tree.nodes[parent].child1 == cur;
        bits[len] = (is_child1 as u8, len as u32);
        len += 1;
        cur = parent as i32;
    }
    let mut code = 0u32;
    for i in (0..len).rev() {
        code = (code << 1) | bits[i].0 as u32;
    }
    (code, len as u32)
}

extern crate alloc;

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    include!("lutcodec_vectors.rs");

    fn roundtrip(name: &str, data: &[u8], weights: &[u32], coded: &[u8]) {
        let tree = build_tree(weights);
        let mut out = Vec::new();
        decode(coded, &tree, data.len(), &mut out).unwrap();
        assert_eq!(out, data, "{name}: decode(coded) != data");
    }

    #[test]
    fn decodes_reference_vectors() {
        roundtrip("ramp", &RAMP_DATA, &RAMP_WEIGHTS, &RAMP_CODED);
        roundtrip(
            "textlike",
            &TEXTLIKE_DATA,
            &TEXTLIKE_WEIGHTS,
            &TEXTLIKE_CODED,
        );
        roundtrip("runs", &RUNS_DATA, &RUNS_WEIGHTS, &RUNS_CODED);
        roundtrip("skewed", &SKEWED_DATA, &SKEWED_WEIGHTS, &SKEWED_CODED);
    }

    #[test]
    fn tree_shape_matches_the_kernel_layout() {
        let tree = build_tree(&[1; 256]);
        // leaves 0..255 carry the weights, links -1
        assert_eq!(
            tree.nodes[0],
            Node {
                weight: 1,
                parent: 256,
                child0: -1,
                child1: -1
            }
        );
        // first internal node = index 256, children are the two lowest-index
        // leaves (equal weights → lowest index wins, strictly)
        assert_eq!(tree.nodes[256].child0, 0);
        assert_eq!(tree.nodes[256].child1, 1);
        // root is entry 510
        assert_eq!(tree.nodes[ROOT].parent, -1);
        // total weight of an all-ones tree = 256 at the root
        assert_eq!(tree.nodes[ROOT].weight, 256);
    }

    #[test]
    fn short_stream_is_reported() {
        let tree = build_tree(&RAMP_WEIGHTS);
        let mut out = Vec::new();
        assert_eq!(
            decode(&[0u8; 2], &tree, 64, &mut out),
            Err(CodecError::UnexpectedEof)
        );
    }
}
