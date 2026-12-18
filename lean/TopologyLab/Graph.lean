/-
Level A, part 3: β₀ = number of connected components.

For a finite graph G on V, C₀ = (V → GF(2)) and im ∂₁ is spanned by the
boundaries e_u + e_w of the edges {u, w} (see `bdCube_edge`: the boundary of
a 1-cube is the sum of its two endpoints). We prove

  dim_{GF(2)} (C₀ ⧸ im ∂₁) = #connected components of G,

via the "sum over each component" map C₀ → GF(2)^{components}, which is
surjective with kernel exactly im ∂₁. Applied to the solution graph of φ
(solutions joined at Hamming distance 1, i.e. the 1-skeleton of K(φ)), this
is "β₀ = number of clusters".
-/
import Mathlib.Combinatorics.SimpleGraph.Connectivity.Finite
import Mathlib.LinearAlgebra.Dimension.Constructions
import Mathlib.LinearAlgebra.Isomorphisms
import Mathlib.LinearAlgebra.Pi
import Mathlib.Algebra.CharP.Two
import Mathlib.Algebra.BigOperators.Pi
import Mathlib.Data.ZMod.Basic
import TopologyLab.Sat

namespace TopologyLab

open Finset Module

noncomputable section

open Classical

variable {V : Type*} [Fintype V] (G : SimpleGraph V)

/-- The basis vector e_v of C₀. -/
abbrev ev (v : V) : V → ZMod 2 := Pi.single v 1

theorem vec_add_self (x : V → ZMod 2) : x + x = 0 := by
  funext d
  simp only [Pi.add_apply, Pi.zero_apply]
  exact CharTwo.add_self_eq_zero (x d)

/-- im ∂₁ ⊆ C₀: the span of the boundaries of the edges. -/
def edgeBoundaries : Submodule (ZMod 2) (V → ZMod 2) :=
  Submodule.span (ZMod 2) {f | ∃ u w, G.Adj u w ∧ f = ev u + ev w}

/-- β₀ := dim H₀ = dim (C₀ ⧸ im ∂₁). -/
def beta0 : ℕ := finrank (ZMod 2) ((V → ZMod 2) ⧸ edgeBoundaries G)

theorem ev_add_ev_mem_of_reachable {u w : V} (h : G.Reachable u w) :
    ev u + ev w ∈ edgeBoundaries G := by
  obtain ⟨p⟩ := h
  induction p with
  | nil => simp [vec_add_self]
  | @cons a b c hab p ih =>
    have key : ev a + ev c = (ev a + ev b) + (ev b + ev c) := by
      rw [add_assoc, ← add_assoc (ev b), vec_add_self, zero_add]
    rw [key]
    refine Submodule.add_mem _ ?_ ih
    exact Submodule.subset_span ⟨a, b, hab, rfl⟩

/-- Sum of the coefficients over each connected component. -/
def compSum : (V → ZMod 2) →ₗ[ZMod 2] (G.ConnectedComponent → ZMod 2) where
  toFun f C := ∑ v ∈ univ.filter (fun v => G.connectedComponentMk v = C), f v
  map_add' f g := by
    funext C
    simp [sum_add_distrib]
  map_smul' a f := by
    funext C
    simp [mul_sum]

theorem compSum_ev (v : V) (C : G.ConnectedComponent) :
    compSum G (ev v) C = if G.connectedComponentMk v = C then 1 else 0 := by
  simp only [compSum, LinearMap.coe_mk, AddHom.coe_mk, Pi.single_apply]
  rw [Finset.sum_ite_eq']
  simp

theorem edgeBoundaries_le_ker : edgeBoundaries G ≤ LinearMap.ker (compSum G) := by
  refine Submodule.span_le.mpr ?_
  rintro f ⟨u, w, huw, rfl⟩
  simp only [SetLike.mem_coe, LinearMap.mem_ker]
  funext C
  have hmk : G.connectedComponentMk u = G.connectedComponentMk w :=
    SimpleGraph.ConnectedComponent.connectedComponentMk_eq_of_adj huw
  rw [map_add, Pi.add_apply, compSum_ev, compSum_ev, hmk, Pi.zero_apply]
  exact CharTwo.add_self_eq_zero _

/-- The representative chosen in each component. -/
def rep (C : G.ConnectedComponent) : V := Quot.out C

theorem mk_rep (C : G.ConnectedComponent) : G.connectedComponentMk (rep G C) = C :=
  Quot.out_eq C

theorem ker_le_edgeBoundaries : LinearMap.ker (compSum G) ≤ edgeBoundaries G := by
  intro f hf
  rw [LinearMap.mem_ker] at hf
  let r : V → V := fun v => rep G (G.connectedComponentMk v)
  have hr : ∀ v, G.Reachable v (r v) := by
    intro v
    apply SimpleGraph.ConnectedComponent.exact
    exact (mk_rep G _).symm
  have decomp : f = ∑ v, f v • (ev v + ev (r v)) + ∑ v, f v • ev (r v) := by
    rw [← sum_add_distrib]
    conv_lhs => rw [pi_eq_sum_univ' f]
    refine Finset.sum_congr rfl fun v _ => ?_
    rw [smul_add, add_assoc, ← smul_add, vec_add_self, smul_zero, add_zero]
  have second : ∑ v, f v • ev (r v) = 0 := by
    rw [← Finset.sum_fiberwise univ (G.connectedComponentMk) (fun v => f v • ev (r v))]
    refine Finset.sum_eq_zero fun C _ => ?_
    have hfib : ∀ v ∈ univ.filter (fun v => G.connectedComponentMk v = C),
        f v • ev (r v) = f v • ev (rep G C) := by
      intro v hv
      simp only [Finset.mem_filter] at hv
      simp [r, hv.2]
    rw [Finset.sum_congr rfl hfib, ← Finset.sum_smul]
    have hC : compSum G f C = 0 := by rw [hf]; rfl
    simp only [compSum, LinearMap.coe_mk, AddHom.coe_mk] at hC
    rw [hC, zero_smul]
  rw [decomp, second, add_zero]
  exact Submodule.sum_mem _ fun v _ =>
    Submodule.smul_mem _ _ (ev_add_ev_mem_of_reachable G (hr v))

theorem compSum_surjective : Function.Surjective (compSum G) := by
  intro g
  refine ⟨∑ C, g C • ev (rep G C), ?_⟩
  funext C'
  rw [map_sum, Finset.sum_apply]
  simp only [map_smul, Pi.smul_apply, compSum_ev, mk_rep, smul_eq_mul, mul_ite, mul_one,
    mul_zero]
  rw [Finset.sum_ite_eq']
  simp

theorem ker_compSum : LinearMap.ker (compSum G) = edgeBoundaries G :=
  le_antisymm (ker_le_edgeBoundaries G) (edgeBoundaries_le_ker G)

/-- **β₀ = number of connected components.** -/
theorem beta0_eq_card_connectedComponent :
    beta0 G = Fintype.card G.ConnectedComponent := by
  unfold beta0
  rw [← ker_compSum G,
    LinearEquiv.finrank_eq ((compSum G).quotKerEquivOfSurjective (compSum_surjective G)),
    Module.finrank_fintype_fun_eq_card]

theorem beta0_eq_natCard_connectedComponent : beta0 G = Nat.card G.ConnectedComponent := by
  rw [beta0_eq_card_connectedComponent, Nat.card_eq_fintype_card]

/-! ### The solution graph of a formula -/

variable {n : ℕ}

/-- Hamming distance between two assignments. -/
def hamming (x y : Assignment n) : ℕ := (univ.filter fun i => x i ≠ y i).card

/-- The 1-skeleton of K(φ): solutions at Hamming distance 1. -/
def solutionGraph (φ : CNF n) : SimpleGraph (solutions φ) where
  Adj x y := hamming x.1 y.1 = 1
  symm := ⟨fun x y h => by simpa [hamming, ne_comm] using h⟩
  loopless := ⟨fun x h => by simp [hamming] at h⟩

/-- β₀ of the solution space of φ equals its number of clusters. -/
theorem beta0_solutions (φ : CNF n) :
    beta0 (solutionGraph φ) = Nat.card (solutionGraph φ).ConnectedComponent :=
  beta0_eq_natCard_connectedComponent _

end

end TopologyLab
