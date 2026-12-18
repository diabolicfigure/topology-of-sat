//! Sparse GF(2) column reduction (the standard persistence algorithm).
//!
//! A column is a sorted list of row indices; `low(c)` is its largest row.
//! Columns are reduced left to right: while another reduced column has the
//! same low, add it (symmetric difference). Afterwards the nonzero columns
//! have pairwise distinct lows, hence are linearly independent, and since
//! every column operation adds an *earlier* column, R = D·V with V upper
//! unitriangular (invertible): rank D = number of nonzero reduced columns.
//!
//! Clearing (twist): a column that is known in advance to reduce to zero can
//! be skipped; see `betti::betti` for when this is valid.

/// Symmetric difference of two sorted index lists.
pub fn xor_sorted(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => {
                out.push(a[i]);
                i += 1;
            }
            std::cmp::Ordering::Greater => {
                out.push(b[j]);
                j += 1;
            }
            std::cmp::Ordering::Equal => {
                i += 1;
                j += 1;
            }
        }
    }
    out.extend_from_slice(&a[i..]);
    out.extend_from_slice(&b[j..]);
    out
}

pub const NONE: u32 = u32::MAX;

#[derive(Clone, Debug, Default)]
pub struct Reduction {
    /// low row of each reduced column, NONE if the column reduced to zero
    /// (or was cleared).
    pub low: Vec<u32>,
    /// pivot_col[row] = column whose low is `row`, NONE otherwise.
    pub pivot_col: Vec<u32>,
    /// Reduced columns (only kept if requested).
    pub reduced: Option<Vec<Vec<u32>>>,
    /// V columns (only kept if requested): R_j = sum of D_i over i in V_j.
    pub v: Option<Vec<Vec<u32>>>,
    pub rank: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ReduceOptions {
    pub keep_reduced: bool,
    pub keep_v: bool,
}

/// Reduce `columns` (each sorted ascending) of a matrix with `n_rows` rows.
/// `skip[j] == true` marks a column known to reduce to zero (clearing).
pub fn reduce(columns: &[Vec<u32>], n_rows: usize, skip: Option<&[bool]>, opts: ReduceOptions) -> Reduction {
    assert!(
        !(opts.keep_v && skip.is_some()),
        "V is only meaningful without clearing (a skipped column has no recorded combination)"
    );
    let mut pivot_col = vec![NONE; n_rows];
    let mut low = vec![NONE; columns.len()];
    let mut reduced: Vec<Vec<u32>> = Vec::with_capacity(if opts.keep_reduced || opts.keep_v { columns.len() } else { 0 });
    // reduced columns of pivots must be kept to continue reducing
    let mut store: Vec<Vec<u32>> = vec![Vec::new(); columns.len()];
    let mut vstore: Vec<Vec<u32>> = if opts.keep_v { vec![Vec::new(); columns.len()] } else { Vec::new() };
    let mut rank = 0;
    for (j, col) in columns.iter().enumerate() {
        if skip.is_some_and(|s| s[j]) {
            continue;
        }
        let mut cur = col.clone();
        let mut vcur = if opts.keep_v { vec![j as u32] } else { Vec::new() };
        while let Some(&l) = cur.last() {
            let p = pivot_col[l as usize];
            if p == NONE {
                break;
            }
            cur = xor_sorted(&cur, &store[p as usize]);
            if opts.keep_v {
                vcur = xor_sorted(&vcur, &vstore[p as usize]);
            }
        }
        if let Some(&l) = cur.last() {
            pivot_col[l as usize] = j as u32;
            low[j] = l;
            rank += 1;
        }
        store[j] = cur;
        if opts.keep_v {
            vstore[j] = vcur;
        }
    }
    if opts.keep_reduced {
        reduced = store;
    }
    Reduction {
        low,
        pivot_col,
        reduced: if opts.keep_reduced { Some(reduced) } else { None },
        v: if opts.keep_v { Some(vstore) } else { None },
        rank,
    }
}

/// Dense-free rank of a GF(2) matrix given by sparse columns.
pub fn rank(columns: &[Vec<u32>], n_rows: usize) -> usize {
    reduce(columns, n_rows, None, ReduceOptions::default()).rank
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dense_rank(cols: &[Vec<u32>], n_rows: usize) -> usize {
        let mut rows: Vec<Vec<bool>> = vec![vec![false; cols.len()]; n_rows];
        for (j, c) in cols.iter().enumerate() {
            for &r in c {
                rows[r as usize][j] ^= true;
            }
        }
        let mut rank = 0;
        let mut col = 0;
        while rank < n_rows && col < cols.len() {
            if let Some(p) = (rank..n_rows).find(|&r| rows[r][col]) {
                rows.swap(rank, p);
                for r in 0..n_rows {
                    if r != rank && rows[r][col] {
                        let pivot = rows[rank].clone();
                        for (a, b) in rows[r].iter_mut().zip(pivot) {
                            *a ^= b;
                        }
                    }
                }
                rank += 1;
            }
            col += 1;
        }
        rank
    }

    #[test]
    fn rank_matches_dense_elimination() {
        let mut s = 7u64;
        let mut next = || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
            (s >> 33) as u32
        };
        for _ in 0..200 {
            let n_rows = 1 + (next() % 12) as usize;
            let n_cols = (next() % 12) as usize;
            let cols: Vec<Vec<u32>> = (0..n_cols)
                .map(|_| {
                    let mut c: Vec<u32> = (0..n_rows as u32).filter(|_| next() % 3 == 0).collect();
                    c.sort();
                    c
                })
                .collect();
            let red = reduce(&cols, n_rows, None, ReduceOptions { keep_reduced: true, keep_v: true });
            assert_eq!(red.rank, dense_rank(&cols, n_rows));
            // R = D V, V upper unitriangular
            let v = red.v.unwrap();
            let r = red.reduced.unwrap();
            for j in 0..n_cols {
                assert_eq!(*v[j].last().unwrap(), j as u32);
                let mut acc: Vec<u32> = Vec::new();
                for &i in &v[j] {
                    acc = xor_sorted(&acc, &cols[i as usize]);
                }
                assert_eq!(acc, r[j]);
            }
        }
    }
}
