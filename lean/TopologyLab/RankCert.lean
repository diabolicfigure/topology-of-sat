/-
Level B soundness: why a rank certificate proves the rank.

The checker receives, for a matrix with columns D₀ … D_{N−1}, a unitriangular
V and computes R_j = D_j + Σ_{i<j, i ∈ V_j} D_i. It accepts the claimed rank r
if the nonzero R_j have pairwise distinct `low` (largest index of a nonzero
entry) and there are r of them. This file proves, for any field K:

* `linearIndependent_of_injective_low`: vectors with pairwise distinct lows are
  linearly independent;
* `span_eq_of_unitriangular`: span{R_j} = span{D_j};
* `rank_certificate_sound`: rank(D) := dim span{D_j} = #{j | R_j ≠ 0}.

Over GF(2) a sorted index array is a vector, symmetric difference is +, and
the last array element is `low`; `TopologyLab.Checker.checkRank` is the
array form of exactly these hypotheses.
-/
import Mathlib.LinearAlgebra.Dimension.Constructions
import Mathlib.LinearAlgebra.FiniteDimensional.Lemmas
import Mathlib.LinearAlgebra.LinearIndependent.Lemmas
import Mathlib.Order.WellFoundedSet

namespace TopologyLab

open Finset Module Submodule

variable {K : Type*} [Field K] [DecidableEq K] {r N : ℕ}

/-- The largest index with a nonzero entry (⊥ for the zero vector). -/
def low (v : Fin r → K) : WithBot (Fin r) := (univ.filter fun i => v i ≠ 0).max

theorem entry_eq_zero_of_low_lt {v : Fin r → K} {i : Fin r} (h : low v < (i : WithBot (Fin r))) :
    v i = 0 := by
  by_contra hne
  have hmem : i ∈ univ.filter (fun i => v i ≠ 0) := by simp [hne]
  exact absurd (Finset.le_max hmem) (not_le.mpr h)

theorem exists_low_of_ne_zero {v : Fin r → K} (hv : v ≠ 0) :
    ∃ i : Fin r, low v = i ∧ v i ≠ 0 := by
  have hne : (univ.filter fun i => v i ≠ 0).Nonempty := by
    by_contra h
    apply hv
    funext i
    by_contra hi
    exact h ⟨i, by simpa using hi⟩
  obtain ⟨i, hi⟩ := Finset.max_of_nonempty hne
  refine ⟨i, hi, ?_⟩
  have := Finset.mem_of_max hi
  simpa using this

/-- Nonzero vectors with pairwise distinct lows are linearly independent. -/
theorem linearIndependent_of_injective_low {ι : Type*} (R : ι → (Fin r → K))
    (hnz : ∀ j, R j ≠ 0) (hinj : Function.Injective fun j => low (R j)) :
    LinearIndependent K R := by
  classical
  rw [linearIndependent_iff']
  intro s g hsum i hi
  by_contra hgi
  set T := s.filter fun j => g j ≠ 0 with hT
  have hTne : T.Nonempty := ⟨i, by simp [hT, hi, hgi]⟩
  obtain ⟨j, hjT, hjmax⟩ := Finset.exists_max_image T (fun j => low (R j)) hTne
  obtain ⟨ℓ, hℓ, hRjℓ⟩ := exists_low_of_ne_zero (hnz j)
  have hj : j ∈ s ∧ g j ≠ 0 := by simpa [hT] using hjT
  have heval := congrFun hsum ℓ
  simp only [Finset.sum_apply, Pi.smul_apply, smul_eq_mul, Pi.zero_apply] at heval
  rw [Finset.sum_eq_single j] at heval
  · exact mul_ne_zero hj.2 hRjℓ heval
  · intro k hks hkj
    by_cases hgk : g k = 0
    · simp [hgk]
    · have hkT : k ∈ T := by simp [hT, hks, hgk]
      have hle : low (R k) ≤ low (R j) := hjmax k hkT
      have hne : low (R k) ≠ low (R j) := fun h => hkj (hinj h)
      have hlt : low (R k) < (ℓ : WithBot (Fin r)) := hℓ ▸ lt_of_le_of_ne hle hne
      simp [entry_eq_zero_of_low_lt hlt]
  · intro hjs
    exact absurd hj.1 hjs

/-- Unitriangular column operations do not change the span. -/
theorem span_eq_of_unitriangular (D R : Fin N → (Fin r → K)) (c : Fin N → Fin N → K)
    (hR : ∀ j, R j = D j + ∑ i ∈ univ.filter (· < j), c i j • D i) :
    span K (Set.range R) = span K (Set.range D) := by
  apply le_antisymm
  · rw [span_le]
    rintro _ ⟨j, rfl⟩
    rw [hR j]
    refine add_mem (subset_span ⟨j, rfl⟩) (sum_mem fun i _ => smul_mem _ _ (subset_span ⟨i, rfl⟩))
  · rw [span_le]
    rintro _ ⟨j, rfl⟩
    refine WellFoundedLT.induction (motive := fun j => D j ∈ span K (Set.range R)) j ?_
    intro j ih
    have hD : D j = R j - ∑ i ∈ univ.filter (· < j), c i j • D i := by
      rw [hR j, add_sub_cancel_right]
    rw [hD]
    refine sub_mem (subset_span ⟨j, rfl⟩) (sum_mem fun i hi => smul_mem _ _ (ih i ?_))
    simpa using hi

/-- **Soundness of the rank certificate**: with R obtained from D by unitriangular
column operations, if the nonzero columns of R have pairwise distinct lows then
rank D = number of nonzero columns of R. -/
theorem rank_certificate_sound (D R : Fin N → (Fin r → K)) (c : Fin N → Fin N → K)
    (hR : ∀ j, R j = D j + ∑ i ∈ univ.filter (· < j), c i j • D i)
    (hlow : ∀ j₁ j₂, R j₁ ≠ 0 → R j₂ ≠ 0 → low (R j₁) = low (R j₂) → j₁ = j₂) :
    finrank K (span K (Set.range D)) = (univ.filter fun j => R j ≠ 0).card := by
  classical
  let R' : {j // R j ≠ 0} → (Fin r → K) := fun j => R j.1
  have hli : LinearIndependent K R' := by
    refine linearIndependent_of_injective_low R' (fun j => j.2) ?_
    intro a b hab
    exact Subtype.ext (hlow a.1 b.1 a.2 b.2 hab)
  have hspan : span K (Set.range R') = span K (Set.range R) := by
    apply le_antisymm
    · exact span_mono (by rintro _ ⟨j, rfl⟩; exact ⟨j.1, rfl⟩)
    · rw [span_le]
      rintro _ ⟨j, rfl⟩
      by_cases hj : R j = 0
      · rw [hj]
        exact zero_mem _
      · exact subset_span ⟨⟨j, hj⟩, rfl⟩
  rw [← span_eq_of_unitriangular D R c hR, ← hspan, finrank_span_eq_card hli,
    Fintype.card_subtype]
