# Topology of SAT Solution Spaces

**Lifecycle of cubical Betti numbers in random and planted 3-SAT**

Homology is used as a measuring instrument for the geometry of satisfying assignments.
The repository contains a Python reference implementation, a Rust engine that reproduces it
exactly and scales to $n = 22$, Lean 4 proofs and certificate checking, and a native UI.

**Scope.** Everything here is a finite-$n$ measurement on random instances. Nothing in this
repository is a claim about P vs NP or about worst-case hardness. A pattern is called a finding
only if it separates real clause streams from a size-matched random null model (§3.3).

---

## 1. Mathematical setup

### 1.1 Solution space as a cubical complex

Let $\varphi$ be a CNF formula on $n$ Boolean variables. Write

$$
S(\varphi) = \{ x \in \{0,1\}^n \mid \varphi(x) = 1 \}
$$

for its set of satisfying assignments.

We view $S(\varphi)$ as a **cubical subcomplex** $K(\varphi)$ of the $n$-dimensional Boolean hypercube:

- **0-faces (vertices):** the points of $S(\varphi)$
- **1-faces (edges):** pairs of solutions at Hamming distance 1
- **$k$-faces:** $k$-dimensional subcubes of the hypercube whose entire vertex set lies in $S(\varphi)$

Equivalently: a set of $k$ free coordinates spans a $k$-cube in $K(\varphi)$ if and only if all $2^k$ assignments obtained by varying those bits (and fixing the rest) satisfy $\varphi$.

### 1.2 Homology

We compute cubical homology of $K(\varphi)$ with coefficients in $\mathrm{GF}(2) = \mathbb{Z}/2\mathbb{Z}$:

$$
\beta_k(\varphi) = \dim_{\mathrm{GF}(2)} H_k\big(K(\varphi);\,\mathrm{GF}(2)\big)
$$

| Symbol | Meaning |
|--------|---------|
| $\beta_0$ | number of connected components (clusters) in the 1-skeleton |
| $\beta_1$ | number of independent 1-dimensional holes (cycles that do not bound a 2-chain) |
| $\beta_2$ | number of independent 2-dimensional voids |

Additional logged quantities:

- **skeleton $\beta_1$**: first Betti number of the pure 1-skeleton (higher faces ignored)
- **fill gap**: skeleton $\beta_1$ minus cubical $\beta_1$ (how many 1-cycles are killed by 2-faces)
- **girth**: length of a shortest cycle of the 1-skeleton when cubical $\beta_1 > 0$

The full 3-skeleton (exact $\beta_2$) is built when $|S| \le 2500$. Above that cap the 2-skeleton
is still built, so cubical $\beta_1$ is always exact and only $\beta_2$ is reported as unknown
(`truncated`). Earlier versions fell back to the 1-skeleton above the cap; on the $n = 14$
snapshot this changed 10 rows (all at $\alpha = 1.0$, cubical $\beta_1 = 0$) and no verdict.

### Intuition.
β₀ is the number of separate pieces the solution set falls into.
β₁ counts independent loops that are not filled by squares (2-faces):
think of a cycle of solutions that you cannot "cap" with neighbouring assignments.
β₂ would be hollow shells in higher dimension.

---

## 2. Experimental protocol: clause-density lifecycle

Rather than drawing an independent formula at each density, we fix a **clause stream** and grow the formula monotonically.

### 2.1 Design

- $k = 3$, full enumeration of $\{0,1\}^n$
- **uniform** and **planted** streams; a stream is an ordered list of random 3-clauses
- At density $\alpha$ the instance consists of the first $m = \mathrm{round}(\alpha \cdot n)$ clauses (Python rounding: ties to even)
- **Planted** streams keep one hidden assignment satisfying at every $\alpha$
- $\alpha$-grid: $1.00, 1.25$; $1.5$ to $3.5$ in steps of $0.1$; $3.75$ to $5.0$ in steps of $0.25$

For every pair $(\text{family},\alpha)$ we record $|S|$, $\beta_0$, cubical $\beta_1$, $\beta_2$, skeleton $\beta_1$, fill gap, girth, and runtime.
With `--extras` the Rust engine also records cluster sizes, frozen fraction, mean and maximal Hamming
distance, cluster diameters, the pairwise-overlap histogram and its widest gap, WalkSAT effort
(5 tries of at most 100 000 flips, median flips) and survey-propagation behaviour.

### 2.2 Success criterion

For a single stream let

- $\alpha_{\mathrm{onset}}$ = first $\alpha$ with cubical $\beta_1 > 0$,
- $\alpha_{\mathrm{death}}$ = first $\alpha$ after the **last** $\alpha$ with cubical $\beta_1 > 0$,
- $\alpha_{\beta_0\text{-peak}}$ = the **first** $\alpha$ at which $\beta_0$ attains its maximum.

The stream is a **success** if

$$
\alpha_{\mathrm{onset}} < \alpha_{\mathrm{death}} \le \alpha_{\beta_0\text{-peak}}
$$

and, in the hard window $\alpha \in [3.5, 4.5]$, neither cubical $\beta_1$ nor $\beta_2$ rises above its maximum before $3.5$.
Otherwise it is `no_signal` (β₁ never positive), `fail_hard_peak`, `fail_beta1_persists`,
`partial_dies_at_unsat` (β₁ only vanishes because $S = \emptyset$) or `fail_order`.

**Change (2026-12).** Earlier code tested $\alpha_{\beta_1\text{-peak}} \le \alpha_{\beta_0\text{-peak}}$,
which is weaker than the rule written here and in the hypothesis ("holes die before the clustering peak").
The code now implements this rule. Because $\beta_0$ often sits on a plateau at its maximum,
we break ties at the first maximum (strict) and also report the result with the last maximum
(`verdict_if_last_beta0_peak`, lenient).

---

## 3. Results

### 3.1 The original snapshot ($n = 14$, 12 + 12 streams, seeds 1000–1023)

| | strict (first β₀ peak) | lenient (last β₀ peak) |
|---|---:|---:|
| success | 14 | 16 |
| fail_order | 3 (seeds 1001, 1018, 1023) | 1 (seed 1001) |
| no_signal | 7 | 7 |
| hard-window peaks | 0 | 0 |

The earlier README reported 17 success / 7 no_signal; that number came from the weaker peak-order test.

![Lifecycle of β₁ and β₀](docs/figures/lifecycle_beta1_beta0.png)

*Left: uniform. Right: planted. Red = fraction of families with cubical β₁ > 0. Blue = mean β₀. Grey band = density window [3.5, 4.5]. (Figures are from the original 24-stream snapshot.)*

![Solution count and mean β₁](docs/figures/solutions_and_beta1.png)

*Green = mean |S| (log scale). Purple = mean cubical β₁.*

![Typical order on successful streams](docs/figures/lifecycle_schematic.png)

*Schematic lifecycle order observed on successful streams.*

Observed order on successful streams: cubical β₁ is born at α ≈ 1.5–2.2, dies at α ≈ 2.0–3.2,
β₀ peaks at α ≈ 2.8–3.5; uniform streams later become unsatisfiable. Planted streams stay
satisfiable and β₁ still vanishes, so the disappearance of holes is not an artefact of an empty solution set.
Fill gaps are large at low α and the girth is 4: most 1-skeleton cycles are filled squares.

### 3.2 Scaling: $n = 12 \dots 22$, 100 + 100 streams per $n$

Full tables with 95 % intervals: [docs/results-report.md](docs/results-report.md).

| $n$ | success / fail_order / no_signal / other | null success | success: real − null |
|---|---|---|---|
| 12 | 104 / 23 / 72 / 1 | 74 % | −22 pp [−29, −14] |
| 14 | 129 / 20 / 49 / 2 | 57 % | +8 pp [−0, +15] |
| 16 | 135 / 28 / 36 / 1 | 36 % | +32 pp [+24, +39] |
| 18 | 143 / 31 / 26 / 0 | 14 % | +58 pp [+50, +64] |
| 20 | 146 / 44 / 8 / 2 | 6 % | +67 pp [+60, +73] |
| 22 | 148 / 46 / 5 / 1 | 2 % | +72 pp [+65, +78] |

### 3.3 Null model

The null replaces $S(\alpha)$ by the first $|S(\alpha)|$ points of a seeded random permutation of
$\{0,1\}^n$: same sizes, nested in α, no clause structure.

- Random subsets have hundreds of holes at α ≈ 1 (dust plus accidental cycles) that die by α ≈ 1.6–1.9.
  So "β₁ is born and then dies" happens in the null as well. At $n = 12$–$14$ the §2.2 verdict
  does **not** separate real streams from the null; the separation appears from $n = 16$ on and grows with $n$.
- The statistic that separates at every size is the *late* hole: cubical β₁ > 0 at some α ≥ 2.
  Real: 40 % ($n = 12$) → 94 % ($n = 22$). Null: ≤ 2 %. The real last-hole α grows with $n$
  (1.66 → 2.72), while the null's shrinks (1.35 → 1.13).
- Holes inside the hard window are rare in real streams (2–8 %) and absent in the null.

### 3.4 Algorithm effort (finite-$n$ correlations)

Over satisfiable rows with α ≥ 2, WalkSAT effort is explained mainly by log|S| (Spearman ≈ −0.8)
and by the frozen fraction (≈ +0.7). The overlap-gap proxy correlates weakly (≈ +0.2).
In the hard window, β₀ has a partial correlation of about −0.2 to −0.27 with effort after controlling for log|S|.
These are correlations on random instances. They are not an overlap-gap property in the
$n \to \infty$ sense and say nothing about worst-case complexity.

---

## 4. What is proven (Lean 4 + Mathlib, `lean/`)

Level A, general theorems (no `sorry`; axioms: `propext`, `Classical.choice`, `Quot.sound`):

- `boundary_comp_boundary`: ∂ ∘ ∂ = 0 on GF(2) cubical chains of the hypercube
- `solutions_prefix_antitone`, `inK_prefix_antitone`: adding clauses shrinks S and K
- `planted_prefix_sat`: every prefix of a planted stream is satisfiable
- `beta0_eq_natCard_connectedComponent`, `beta0_solutions`: dim coker ∂₁ = number of components of the solution graph
- `finrank_homology`, `betti_formula`: β_k = dim C_k − rank ∂_k − rank ∂_{k+1}
- `rank_certificate_sound`: a unitriangular V with R = ∂V having distinct pivots certifies rank ∂

Level B, certificates: the Rust engine writes, for each prefix, the clauses, claimed (|S|, β₀, β₁, β₂),
rank certificates for ∂₁, ∂₂, ∂₃, a spanning forest and an H₁ basis with dual cocycles.
The Lean checker (`lake exe tlabverify`) re-enumerates S from the clauses and checks everything.
**All 5800 certificates at $n = 12$ (every prefix of 200 streams) and a 580-certificate sample at $n = 14$ are verified.**
Tampered certificates (wrong claim, extra clause, broken cocycle, wrong rank) are rejected.

Level C (finite claim derived from the verified certificates): at $n = 12$, every verified
prefix with $m > 51$ clauses has cubical $\beta_1 = 0$, and at $n = 14$ every one with $m > 52$.

Trust boundary: the checker runs as compiled Lean code (`native_decide` and the executable trust the
Lean compiler). The link between the array-based checker and the vector-space theorems was established
by reading the code. It is not a formal refinement proof.

---

## 5. Layout

```
crates/core       bit-exact CPython RNG port, clause streams, bitset enumeration, cubical complexes, stats, WalkSAT, SP
crates/homology   sparse GF(2) reduction (clearing, twist), elementary collapses, Betti numbers, persistence barcodes
crates/engine     runs, events, checkpoint/resume, CSV/JSON output, cross-validation, certificate generation (`tlab` CLI)
crates/cert       certificate format, builder and independent Rust checker
crates/app        native UI (egui + wgpu): solution space, lifecycle, barcode, clause flow, job console, Lean status, comparison
lean/             Lean 4 + Mathlib proofs and the certificate checker `tlabverify`
python_ref/       original Python implementation (reference; Rust is cross-validated against it)
results/          CSV/JSON outputs; results/rust/ scaling runs; results/certs/ manifests and Lean reports
docs/             technical note, results report, figures
```

---

## 6. Reproduce

Python 3.9+ (standard library only):

```bash
cd python_ref
python3 -m unittest discover -s tests -v
python3 -m satlab.lifecycle --n 14 --k 3 --families 12 --kind uniform,planted --seed0 1000 \
  --max-vertices-dim3 2500 --null-reps 4 --out ../results/path_c_n14.csv
```

Expected: 14 `success`, 3 `fail_order`, 7 `no_signal` (lenient: 16 / 1 / 7).

Rust (same rows as Python, timing columns excluded; about 0.6 s instead of about 90 s):

```bash
cargo test --release
cargo run --release --bin tlab -- lifecycle --n 14 --families 12 --null-reps 4 --out results/rust/path_c_n14.csv
cargo run --release --bin tlab -- crossval --python results/path_c_n14.csv --rust results/rust/path_c_n14.csv \
  --python-null results/path_c_n14.null.csv --rust-null results/rust/path_c_n14.null.csv
# scaling run used in §3.2 (n=22: about 50 min on 4 threads)
cargo run --release --bin tlab -- lifecycle --n 16 --families 100 --null-reps 4 --extras --barcodes --out results/rust/n16_f100.csv
python3 python_ref/tools/analyze_results.py          # writes docs/results-report.md
```

Certificates and Lean:

```bash
cargo run --release --bin tlab -- cert --n 12 --families 100 --out results/certs/n12
cd lean && lake build && lake exe tlabverify ../results/certs/n12   # writes lean_verification.json
```

UI (run from the repository root):

```bash
cargo run --release --bin tlab-app
```

Certificate JSON files are not checked in (n12 is about 180 MB). The manifests and Lean reports are, and the commands above regenerate them deterministically.

---

## 7. Related work

Solution-space geometry of random SAT (clustering / shattering) is a standard line: Achlioptas, Mézard–Zecchina, Coja-Oghlan and others. Those works primarily track how many clusters exist. Homology asks a finer question about holes inside or among clusters. The null comparison above shows which parts of the β₁ lifecycle are specific to clause structure and which are shared with random sets of the same size.

---

## License

MIT. JetBrains Mono (crates/app/assets/fonts) is under the SIL Open Font License 1.1 (`OFL.txt`).

---

## Citation

If you use this code or data, please cite:

> Topology of SAT Solution Spaces: Lifecycle of cubical Betti numbers in random and planted 3-SAT.
> GitHub repository: https://github.com/diabolicfigure/topology-of-sat

```bibtex
@misc{topology-of-sat-2026,
  title        = {Topology of SAT Solution Spaces: Lifecycle of Cubical Betti Numbers in Random and Planted 3-SAT},
  author       = {diabolicfigure},
  year         = {2026},
  howpublished = {\url{https://github.com/diabolicfigure/topology-of-sat}},
  note         = {n=12--22 experiments with Lean-checked certificates}
}
```
