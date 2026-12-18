/-
Level A, part 1: CNF formulas, solution sets, monotonicity, planted streams.
-/
import Mathlib.Data.Fintype.Pi
import Mathlib.Data.Finset.Basic
import Mathlib.Data.List.Basic

namespace TopologyLab

/-- An assignment of the hypercube {0,1}ⁿ. -/
abbrev Assignment (n : ℕ) := Fin n → Bool

/-- A literal: variable `var`, required value `val` (`true` for x, `false` for ¬x). -/
structure Lit (n : ℕ) where
  var : Fin n
  val : Bool
  deriving DecidableEq

def Lit.eval {n : ℕ} (l : Lit n) (x : Assignment n) : Bool := x l.var == l.val

abbrev Clause (n : ℕ) := List (Lit n)

def Clause.eval {n : ℕ} (c : Clause n) (x : Assignment n) : Bool := c.any (·.eval x)

abbrev CNF (n : ℕ) := List (Clause n)

def CNF.eval {n : ℕ} (φ : CNF n) (x : Assignment n) : Bool := φ.all (·.eval x)

/-- S(φ): the satisfying assignments. -/
def solutions {n : ℕ} (φ : CNF n) : Finset (Assignment n) :=
  Finset.univ.filter fun x => φ.eval x = true

theorem mem_solutions {n : ℕ} {φ : CNF n} {x : Assignment n} :
    x ∈ solutions φ ↔ ∀ c ∈ φ, c.eval x = true := by
  simp [solutions, CNF.eval]

/-- Monotonicity: adding clauses can only remove solutions, S(φ ∧ ψ) ⊆ S(φ). -/
theorem solutions_append_subset {n : ℕ} (φ ψ : CNF n) : solutions (φ ++ ψ) ⊆ solutions φ := by
  intro x hx
  rw [mem_solutions] at hx ⊢
  exact fun c hc => hx c (List.mem_append_left ψ hc)

/-- The single-clause step S(φ ∧ c) ⊆ S(φ). -/
theorem solutions_snoc_subset {n : ℕ} (φ : CNF n) (c : Clause n) :
    solutions (φ ++ [c]) ⊆ solutions φ :=
  solutions_append_subset φ [c]

/-- Prefixes of one clause stream form a decreasing family of solution sets. -/
theorem solutions_prefix_antitone {n : ℕ} (stream : List (Clause n)) {m m' : ℕ} (h : m ≤ m') :
    solutions (stream.take m') ⊆ solutions (stream.take m) := by
  intro x hx
  rw [mem_solutions] at hx ⊢
  intro c hc
  have htake : stream.take m = (stream.take m').take m := by
    rw [List.take_take]
    congr 1
    omega
  rw [htake] at hc
  exact hx c (List.mem_of_mem_take hc)

/-- Planted streams: if every clause of the stream is satisfied by `p`, then
`p` is a solution of every prefix, so every prefix is satisfiable. -/
theorem planted_mem_prefix {n : ℕ} (stream : List (Clause n)) (p : Assignment n)
    (hp : ∀ c ∈ stream, c.eval p = true) (m : ℕ) : p ∈ solutions (stream.take m) := by
  rw [mem_solutions]
  exact fun c hc => hp c (List.mem_of_mem_take hc)

theorem planted_prefix_sat {n : ℕ} (stream : List (Clause n)) (p : Assignment n)
    (hp : ∀ c ∈ stream, c.eval p = true) (m : ℕ) : (solutions (stream.take m)).Nonempty :=
  ⟨p, planted_mem_prefix stream p hp m⟩

/-- The planted generator keeps a clause only if the plant satisfies it, so the
hypothesis of `planted_mem_prefix` holds for its output. -/
theorem planted_filter_ok {n : ℕ} (candidates : List (Clause n)) (p : Assignment n) :
    ∀ c ∈ candidates.filter (fun c => c.eval p), c.eval p = true := by
  intro c hc
  simpa using (List.mem_filter.mp hc).2

end TopologyLab
