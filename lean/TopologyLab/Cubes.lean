/-
Level A, part 2: the cubical structure of {0,1}ⁿ, the GF(2) boundary operator,
∂ ∘ ∂ = 0, and the induced subcomplex K(S).

A subcube is a map `Fin n → Option Bool`: coordinate i is fixed to `b`
(`some b`) or free (`none`). Its dimension is the number of free coordinates.
Its facets fix one free coordinate to `false` or `true`. Chains are functions
`Cube n → ZMod 2` (all cubes of the hypercube); the boundary of a cube is the
sum of its 2·dim facets.
-/
import Mathlib.Algebra.BigOperators.Pi
import Mathlib.Algebra.CharP.Two
import Mathlib.Data.ZMod.Basic
import Mathlib.Data.Fintype.Pi
import Mathlib.Data.Fintype.Option
import Mathlib.Data.Fintype.Prod
import Mathlib.LinearAlgebra.Pi
import TopologyLab.Sat

namespace TopologyLab

open Finset

variable {n : ℕ}

/-- A subcube of {0,1}ⁿ. -/
abbrev Cube (n : ℕ) := Fin n → Option Bool

namespace Cube

/-- The free coordinates. -/
def free (c : Cube n) : Finset (Fin n) := univ.filter fun i => c i = none

def dim (c : Cube n) : ℕ := c.free.card

/-- `x` is a vertex of `c`. -/
def IsVertex (c : Cube n) (x : Assignment n) : Prop := ∀ i b, c i = some b → x i = b

/-- The facet of `c` obtained by fixing coordinate `i` to `b`. -/
def face (c : Cube n) (i : Fin n) (b : Bool) : Cube n := Function.update c i (some b)

/-- The 0-cube whose only vertex is `x`. -/
def ofVertex (x : Assignment n) : Cube n := fun i => some (x i)

theorem mem_free {c : Cube n} {i : Fin n} : i ∈ c.free ↔ c i = none := by
  simp [free]

theorem free_face (c : Cube n) (i : Fin n) (b : Bool) : (c.face i b).free = c.free.erase i := by
  ext j
  rw [Finset.mem_erase, mem_free, mem_free]
  by_cases h : j = i
  · subst h
    simp [face]
  · simp [face, Function.update_of_ne h, h]

theorem dim_face (c : Cube n) {i : Fin n} (hi : i ∈ c.free) (b : Bool) :
    (c.face i b).dim = c.dim - 1 := by
  simp [dim, free_face, card_erase_of_mem hi]

theorem isVertex_ofVertex_iff (x y : Assignment n) : (ofVertex x).IsVertex y ↔ y = x := by
  constructor
  · intro h
    funext i
    exact h i (x i) rfl
  · rintro rfl i b hb
    simpa [ofVertex] using hb

end Cube

/-- GF(2)-chains on the cubes of {0,1}ⁿ. -/
abbrev Chain (n : ℕ) := Cube n → ZMod 2

/-- Boundary of one cube: the sum of its facets. -/
def bdCube (c : Cube n) : Chain n :=
  ∑ i ∈ c.free, ∑ b : Bool, Pi.single (c.face i b) 1

/-- The boundary operator ∂ on GF(2)-chains. -/
def boundary : Chain n →ₗ[ZMod 2] Chain n where
  toFun f := ∑ c, f c • bdCube c
  map_add' f g := by simp [add_smul, sum_add_distrib]
  map_smul' a f := by simp [smul_sum, smul_smul]

theorem boundary_apply (f : Chain n) : boundary f = ∑ c, f c • bdCube c := rfl

theorem boundary_single (c : Cube n) : boundary (Pi.single c 1) = bdCube c := by
  rw [boundary_apply, Finset.sum_eq_single c]
  · simp
  · intro d _ hd
    simp [Pi.single_apply, hd]
  · simp

theorem chain_add_self (x : Chain n) : x + x = 0 := by
  funext d
  simp only [Pi.add_apply, Pi.zero_apply]
  exact CharTwo.add_self_eq_zero (x d)

/-- The (i, j) block of ∂∂c: fix i then j, all four value choices. -/
def pairTerm (c : Cube n) (i j : Fin n) : Chain n :=
  ∑ b : Bool, ∑ b' : Bool, Pi.single ((c.face i b).face j b') 1

theorem pairTerm_comm (c : Cube n) {i j : Fin n} (h : i ≠ j) : pairTerm c i j = pairTerm c j i := by
  unfold pairTerm
  rw [Finset.sum_comm]
  refine Finset.sum_congr rfl fun b' _ => Finset.sum_congr rfl fun b _ => ?_
  simp only [Cube.face]
  rw [Function.update_comm h]

/-- ∂(∂c) = 0 for every cube c: each codimension-2 face appears twice. -/
theorem boundary_bdCube (c : Cube n) : boundary (bdCube c) = 0 := by
  have h1 : boundary (bdCube c) = ∑ i ∈ c.free, ∑ b : Bool, bdCube (c.face i b) := by
    conv_lhs => rw [bdCube]
    simp only [map_sum, boundary_single]
  have h2 : ∀ i ∈ c.free, ∑ b : Bool, bdCube (c.face i b) = ∑ j ∈ c.free.erase i, pairTerm c i j := by
    intro i _
    simp only [bdCube, Cube.free_face, pairTerm]
    rw [Finset.sum_comm]
  rw [h1, Finset.sum_congr rfl h2]
  have h3 : ∑ i ∈ c.free, ∑ j ∈ c.free.erase i, pairTerm c i j =
      ∑ p ∈ c.free ×ˢ c.free, (if p.2 ≠ p.1 then pairTerm c p.1 p.2 else 0) := by
    rw [Finset.sum_product]
    refine Finset.sum_congr rfl fun i _ => ?_
    rw [← Finset.sum_filter, Finset.filter_ne']
  rw [h3]
  refine Finset.sum_involution (fun p _ => (p.2, p.1)) ?_ ?_ ?_ ?_
  · rintro ⟨i, j⟩ _
    by_cases hij : j = i
    · subst hij
      simp
    · have hji : i ≠ j := fun h => hij h.symm
      simp only [ne_eq, hij, not_false_eq_true, ↓reduceIte, hji]
      rw [pairTerm_comm c hji]
      exact chain_add_self _
  · rintro ⟨i, j⟩ _ hne heq
    simp only [Prod.mk.injEq] at heq
    simp [heq.1] at hne
  · rintro ⟨i, j⟩ hp
    simp only [Finset.mem_product] at hp ⊢
    exact ⟨hp.2, hp.1⟩
  · intro p _
    rfl

/-- **∂ ∘ ∂ = 0** over GF(2). -/
theorem boundary_boundary (f : Chain n) : boundary (boundary f) = 0 := by
  rw [boundary_apply f, map_sum]
  simp [boundary_bdCube]

theorem boundary_comp_boundary : (boundary : Chain n →ₗ[ZMod 2] Chain n) ∘ₗ boundary = 0 := by
  refine LinearMap.ext fun f => ?_
  rw [LinearMap.comp_apply, boundary_boundary, LinearMap.zero_apply]

/-- The boundary of a 1-cube is the sum of its two endpoints. -/
theorem bdCube_edge (c : Cube n) (i : Fin n) (h : c.free = {i}) :
    bdCube c = Pi.single (c.face i false) 1 + Pi.single (c.face i true) 1 := by
  simp [bdCube, h, add_comm]

/-! ### The induced complex K(S) -/

/-- `c ∈ K(S)`: every vertex of `c` lies in `S`. -/
def InK (S : Finset (Assignment n)) (c : Cube n) : Prop := ∀ x, c.IsVertex x → x ∈ S

/-- K(S) is closed under taking facets, hence a subcomplex. -/
theorem InK.face {S : Finset (Assignment n)} {c : Cube n} (h : InK S c) {i : Fin n}
    (hi : c i = none) (b : Bool) : InK S (c.face i b) := by
  intro x hx
  apply h x
  intro j b' hj
  by_cases hji : j = i
  · subst hji
    simp [hi] at hj
  · apply hx j b'
    simpa [Cube.face, Function.update_of_ne hji] using hj

theorem inK_ofVertex {S : Finset (Assignment n)} {x : Assignment n} :
    InK S (Cube.ofVertex x) ↔ x ∈ S := by
  constructor
  · intro h
    exact h x ((Cube.isVertex_ofVertex_iff x x).mpr rfl)
  · intro hx y hy
    rwa [(Cube.isVertex_ofVertex_iff x y).mp hy]

theorem InK.mono {S T : Finset (Assignment n)} (hST : S ⊆ T) {c : Cube n} (h : InK S c) :
    InK T c :=
  fun x hx => hST (h x hx)

/-- Monotonicity on the level of complexes: K(stream[:m']) ⊆ K(stream[:m]) for m ≤ m'. -/
theorem inK_prefix_antitone (stream : List (Clause n)) {m m' : ℕ} (h : m ≤ m') {c : Cube n}
    (hc : InK (solutions (stream.take m')) c) : InK (solutions (stream.take m)) c :=
  hc.mono (solutions_prefix_antitone stream h)

/-- The boundary of a cube of K(S) is supported on K(S). -/
theorem bdCube_support {S : Finset (Assignment n)} {c : Cube n} (h : InK S c) {d : Cube n}
    (hd : bdCube c d ≠ 0) : InK S d := by
  simp only [bdCube, Finset.sum_apply, Pi.single_apply] at hd
  obtain ⟨i, hi, hne⟩ := Finset.exists_ne_zero_of_sum_ne_zero hd
  obtain ⟨b, -, hb⟩ := Finset.exists_ne_zero_of_sum_ne_zero hne
  by_cases hdb : d = c.face i b
  · subst hdb
    exact h.face (Cube.mem_free.mp hi) b
  · simp [hdb] at hb

/-- ∂ maps chains of K(S) to chains of K(S): together with ∂∘∂ = 0, the chains
supported on K(S) form a chain complex, whose homology is the cubical homology
of the induced complex. -/
theorem boundary_support {S : Finset (Assignment n)} {f : Chain n}
    (hf : ∀ c, f c ≠ 0 → InK S c) {d : Cube n} (hd : boundary f d ≠ 0) : InK S d := by
  rw [boundary_apply, Finset.sum_apply] at hd
  obtain ⟨c, -, hc⟩ := Finset.exists_ne_zero_of_sum_ne_zero hd
  simp only [Pi.smul_apply, smul_eq_mul] at hc
  have hfc : f c ≠ 0 := left_ne_zero_of_mul hc
  exact bdCube_support (hf c hfc) (right_ne_zero_of_mul hc)

end TopologyLab
