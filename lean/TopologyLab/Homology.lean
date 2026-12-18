/-
Level A, part 4: the Betti-number formula used by the checker.

For linear maps d₂ : C₂ → C₁ and d₁ : C₁ → C₀ with d₁ ∘ d₂ = 0, the homology
H = ker d₁ ⧸ im d₂ satisfies

  dim H = dim C₁ − rank d₁ − rank d₂.

With d₁ = ∂_k and d₂ = ∂_{k+1} this is β_k = (#k-cells − rank ∂_k) − rank ∂_{k+1},
exactly what `TopologyLab.Checker.check` computes from verified ranks.
-/
import Mathlib.LinearAlgebra.Dimension.RankNullity
import Mathlib.LinearAlgebra.FiniteDimensional.Lemmas
import Mathlib.Algebra.Module.Submodule.Map

namespace TopologyLab

open Module

variable {K C₀ C₁ C₂ : Type*} [Field K]
  [AddCommGroup C₀] [Module K C₀] [AddCommGroup C₁] [Module K C₁] [AddCommGroup C₂] [Module K C₂]

/-- im d₂ as a submodule of ker d₁ (requires d₁ ∘ d₂ = 0 to be meaningful). -/
def boundariesIn (d₁ : C₁ →ₗ[K] C₀) (d₂ : C₂ →ₗ[K] C₁) : Submodule K (LinearMap.ker d₁) :=
  (LinearMap.range d₂).comap (LinearMap.ker d₁).subtype

/-- Homology at C₁. -/
abbrev Homology (d₁ : C₁ →ₗ[K] C₀) (d₂ : C₂ →ₗ[K] C₁) :=
  LinearMap.ker d₁ ⧸ boundariesIn d₁ d₂

theorem range_le_ker {d₁ : C₁ →ₗ[K] C₀} {d₂ : C₂ →ₗ[K] C₁} (h : d₁ ∘ₗ d₂ = 0) :
    LinearMap.range d₂ ≤ LinearMap.ker d₁ := by
  rintro _ ⟨x, rfl⟩
  rw [LinearMap.mem_ker, ← LinearMap.comp_apply, h, LinearMap.zero_apply]

/-- **dim H₁ + rank d₂ + rank d₁ = dim C₁.** -/
theorem finrank_homology [FiniteDimensional K C₁] {d₁ : C₁ →ₗ[K] C₀} {d₂ : C₂ →ₗ[K] C₁}
    (h : d₁ ∘ₗ d₂ = 0) :
    finrank K (Homology d₁ d₂) + finrank K (LinearMap.range d₂) + finrank K (LinearMap.range d₁) =
      finrank K C₁ := by
  have hq := Submodule.finrank_quotient_add_finrank (boundariesIn d₁ d₂)
  have he : finrank K (boundariesIn d₁ d₂) = finrank K (LinearMap.range d₂) :=
    (Submodule.comapSubtypeEquivOfLe (range_le_ker h)).finrank_eq
  have hrn := LinearMap.finrank_range_add_finrank_ker d₁
  calc finrank K (Homology d₁ d₂) + finrank K (LinearMap.range d₂) + finrank K (LinearMap.range d₁)
      = (finrank K (Homology d₁ d₂) + finrank K (boundariesIn d₁ d₂)) +
          finrank K (LinearMap.range d₁) := by rw [he]
    _ = finrank K (LinearMap.ker d₁) + finrank K (LinearMap.range d₁) := by rw [hq]
    _ = finrank K C₁ := by rw [add_comm]; exact hrn

/-- The checker's formula: β = dim C₁ − rank d₁ − rank d₂. -/
theorem betti_formula [FiniteDimensional K C₁] {d₁ : C₁ →ₗ[K] C₀} {d₂ : C₂ →ₗ[K] C₁}
    (h : d₁ ∘ₗ d₂ = 0) :
    finrank K (Homology d₁ d₂) =
      finrank K C₁ - finrank K (LinearMap.range d₁) - finrank K (LinearMap.range d₂) := by
  have := finrank_homology h
  omega

end TopologyLab
