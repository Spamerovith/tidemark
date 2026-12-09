//! Design A "Midnight Atlas" colours.

/// Muted country colours (sRGB).
pub const COUNTRY_COLORS: [[u8; 3]; 7] = [
    [0x4C, 0x86, 0xB8],
    [0x7D, 0x74, 0xA3],
    [0x52, 0x89, 0x7D],
    [0x9C, 0x7E, 0x64],
    [0x8A, 0x87, 0x61],
    [0x6E, 0x7F, 0x98],
    [0x5D, 0x68, 0x7B],
];

pub const OCEAN: [u8; 3] = [0x0A, 0x10, 0x1C];
pub const LAND: [u8; 3] = [0x18, 0x23, 0x3A];
pub const ACCENT: [u8; 3] = [0x3D, 0xE0, 0xC5];
pub const ACCENT_INK: [u8; 3] = [0x04, 0x22, 0x1D];
pub const TEXT: [u8; 3] = [0xE8, 0xEE, 0xF7];
pub const TEXT_DIM: [u8; 3] = [0x8C, 0x9A, 0xB0];

/// Choose a colour for every node of a graph so that neighbours differ when
/// possible. Deterministic: nodes are processed by descending degree, then
/// index; ties between free colours are broken by a per-node hash so that
/// the map does not look striped.
pub fn color_graph(n: usize, edges: &[(usize, usize)], k: usize, seed: &[u64]) -> Vec<usize> {
    let mut adj = vec![Vec::new(); n];
    for &(a, b) in edges {
        if a != b {
            adj[a].push(b);
            adj[b].push(a);
        }
    }
    for a in &mut adj {
        a.sort_unstable();
        a.dedup();
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(adj[i].len()), i));
    let mut color = vec![usize::MAX; n];
    for &i in &order {
        let mut used = vec![0usize; k];
        for &j in &adj[i] {
            if color[j] != usize::MAX {
                used[color[j]] += 1;
            }
        }
        let start = (seed.get(i).copied().unwrap_or(i as u64) % k as u64) as usize;
        let mut best = start;
        for d in 0..k {
            let c = (start + d) % k;
            if used[c] < used[best] {
                best = c;
            }
        }
        color[i] = best;
    }
    color
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_differ_on_planar_graph() {
        // a wheel graph: hub 0 with a 6-cycle around it
        let mut e = vec![];
        for i in 1..=6 {
            e.push((0, i));
            e.push((i, if i == 6 { 1 } else { i + 1 }));
        }
        let c = color_graph(7, &e, 7, &[3, 1, 4, 1, 5, 9, 2]);
        for &(a, b) in &e {
            assert_ne!(c[a], c[b]);
        }
    }
}
