//! Automatic merging of too-small provinces into same-country neighbours.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// Input province for merging.
pub struct Node {
    pub country: u32,
    pub area: f64,
}

/// Merge provinces whose area is below `min_area` into the same-country
/// neighbour with the longest shared border, smallest first, until every
/// group is large enough or has no same-country neighbour. `shared` holds
/// `(a, b, length)` for adjacent provinces. Returns the group id (smallest
/// member index of the group's representative chain) per province, numbered
/// densely `0..groups` in order of first appearance.
pub fn merge_small(nodes: &[Node], shared: &[(u32, u32, f64)], min_area: f64) -> Vec<u32> {
    let n = nodes.len();
    let mut parent: Vec<usize> = (0..n).collect();
    let mut area: Vec<f64> = nodes.iter().map(|x| x.area).collect();
    // adjacency per representative: neighbour rep -> shared length
    let mut adj: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); n];
    for &(a, b, l) in shared {
        let (a, b) = (a as usize, b as usize);
        if a == b || nodes[a].country != nodes[b].country {
            continue;
        }
        *adj[a].entry(b).or_default() += l;
        *adj[b].entry(a).or_default() += l;
    }
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    // min-heap on (area, index); entries are re-validated when popped
    let key = |a: f64| (a * 1e3) as i64;
    let mut heap: BinaryHeap<Reverse<(i64, usize)>> = (0..n)
        .filter(|&i| area[i] < min_area)
        .map(|i| Reverse((key(area[i]), i)))
        .collect();
    while let Some(Reverse((k, g))) = heap.pop() {
        if find(&mut parent, g) != g || key(area[g]) != k || area[g] >= min_area {
            continue;
        }
        // best neighbour: longest shared border, then smaller area, then index
        let best = adj[g].iter().map(|(&o, &l)| (o, l)).max_by(|a, b| {
            a.1.total_cmp(&b.1)
                .then_with(|| area[b.0].total_cmp(&area[a.0]))
                .then(b.0.cmp(&a.0))
        });
        let Some((o, _)) = best else { continue };
        // merge g into o (o stays representative)
        parent[g] = o;
        area[o] += area[g];
        let ga = std::mem::take(&mut adj[g]);
        for (x, l) in ga {
            if x == o {
                continue;
            }
            adj[x].remove(&g);
            *adj[x].entry(o).or_default() += l;
            *adj[o].entry(x).or_default() += l;
        }
        adj[o].remove(&g);
        if area[o] < min_area {
            heap.push(Reverse((key(area[o]), o)));
        }
    }
    let mut ids = vec![u32::MAX; n];
    let mut out = vec![0u32; n];
    let mut next = 0u32;
    for (i, slot) in out.iter_mut().enumerate() {
        let r = find(&mut parent, i);
        if ids[r] == u32::MAX {
            ids[r] = next;
            next += 1;
        }
        *slot = ids[r];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_small_into_longest_neighbour() {
        // 0 small, touches 1 (len 1) and 2 (len 5); 3 is another country
        let nodes = vec![
            Node {
                country: 0,
                area: 1.0,
            },
            Node {
                country: 0,
                area: 100.0,
            },
            Node {
                country: 0,
                area: 100.0,
            },
            Node {
                country: 1,
                area: 1.0,
            },
        ];
        let g = merge_small(&nodes, &[(0, 1, 1.0), (0, 2, 5.0), (0, 3, 9.0)], 10.0);
        assert_eq!(g[0], g[2]);
        assert_ne!(g[0], g[1]);
        assert_ne!(g[3], g[0]);
        assert_eq!(*g.iter().max().unwrap(), 2);
    }

    #[test]
    fn chain_of_small_ones_grows_until_big_enough() {
        let nodes: Vec<Node> = (0..6)
            .map(|_| Node {
                country: 0,
                area: 1.0,
            })
            .collect();
        let shared: Vec<(u32, u32, f64)> = (0..5).map(|i| (i, i + 1, 1.0)).collect();
        let g = merge_small(&nodes, &shared, 3.0);
        let groups = *g.iter().max().unwrap() + 1;
        assert!(groups <= 2, "{g:?}");
        // every group reaches the threshold
        for gi in 0..groups {
            let a: f64 = g.iter().filter(|&&x| x == gi).count() as f64;
            assert!(a >= 3.0);
        }
    }

    #[test]
    fn isolated_small_stays() {
        let nodes = vec![
            Node {
                country: 0,
                area: 1.0,
            },
            Node {
                country: 1,
                area: 1.0,
            },
        ];
        let g = merge_small(&nodes, &[(0, 1, 1.0)], 10.0);
        assert_eq!(g, vec![0, 1]);
    }
}
