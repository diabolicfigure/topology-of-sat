/-
TopologyLab: Lean 4 + Mathlib side of the topology lab.

Level A (definitions and general theorems, all proved):
* `TopologyLab.Sat`      — CNF, S(φ), monotonicity S(φ∧ψ) ⊆ S(φ), planted streams stay SAT.
* `TopologyLab.Cubes`    — subcubes of {0,1}ⁿ, the GF(2) boundary, ∂∘∂ = 0, K(S) closed
                            under faces and preserved by ∂, K monotone along a stream.
* `TopologyLab.Graph`    — β₀ = dim C₀/im ∂₁ = number of connected components.
* `TopologyLab.Homology` — dim H = dim C − rank ∂ − rank ∂' (the checker's formula).

Level B (certificates):
* `TopologyLab.RankCert` — soundness of rank certificates (proved).
* `TopologyLab.Checker`  — the executable checker (`lake exe tlabverify`).
* `TopologyLab.Examples` — certificates checked as theorems via `native_decide`.

None of this concerns P vs NP. "Verified" means: this measurement was
computed correctly according to these definitions.
-/
import TopologyLab.Sat
import TopologyLab.Cubes
import TopologyLab.Graph
import TopologyLab.Homology
import TopologyLab.RankCert
import TopologyLab.Checker
import TopologyLab.Examples
