/-
Certificates checked as Lean theorems.

`verifiesAs json n β₀ β₁ β₂` runs the full checker (brute-force S(φ), canonical
complex, rank/forest/H₁ witnesses) and compares with the stated Betti numbers.
The theorems below are closed by `native_decide`, i.e. by evaluating the
checker in compiled code. That is the same trust base as `lake exe tlabverify`
(the Lean compiler), stated in theorem form. A wrong certificate makes the
theorem fail to compile.
-/
import TopologyLab.Checker

namespace TopologyLab.Examples

open TopologyLab.Checker

def verifiesAs (json : String) (nSol b0 b1 b2 : Nat) : Bool :=
  match parseCertificate json >>= check with
  | .ok c => c.n_solutions == nSol && c.beta0 == b0 && c.beta1 == b1 && c.beta2 == b2
  | .error _ => false

/-- (x₁ ∨ ¬x₂ ∨ x₃) ∧ (¬x₁ ∨ x₂ ∨ ¬x₃): Q₃ minus two antipodal vertices,
an induced hexagon: one unfilled 1-cycle. -/
def hexagon : String :=
  r#"{"version":1,"id":"hexagon","n":3,"clauses":[[1,-2,3],[-1,2,-3]],"claim":{"n_solutions":6,"beta0":1,"beta1":1,"beta2":0},"beta0":{"parent":[0,0,1,0,3,2],"depth":[0,1,2,1,2,3]},"rank_d1":{"rank":5,"v":[[0],[1],[2],[3],[4],[0,1,2,3,4,5]]},"rank_d2":{"rank":0,"v":[]},"rank_d3":{"rank":0,"v":[]},"h1":{"cycles":[[0,1,2,3,4,5]],"cocycles":[[0]]}}"#

theorem hexagon_betti : verifiesAs hexagon 6 1 1 0 = true := by native_decide

/-- (x₁ ⊕ x₂) ∧ (x₃ ⊕ x₄) as 2-CNF: four pairwise non-adjacent solutions. -/
def fourPoints : String :=
  r#"{"version":1,"id":"torus4","n":4,"clauses":[[1,2],[-1,-2],[3,4],[-3,-4]],"claim":{"n_solutions":4,"beta0":4,"beta1":0,"beta2":0},"beta0":{"parent":[0,1,2,3],"depth":[0,0,0,0]},"rank_d1":{"rank":0,"v":[]},"rank_d2":{"rank":0,"v":[]},"rank_d3":{"rank":0,"v":[]},"h1":{"cycles":[],"cocycles":[]}}"#

theorem fourPoints_betti : verifiesAs fourPoints 4 4 0 0 = true := by native_decide

/-- A tampered claim (β₁ = 0 for the hexagon) is rejected. -/
theorem hexagon_wrong_claim_rejected :
    verifiesAs (hexagon.replace "\"beta1\":1" "\"beta1\":0") 6 1 0 0 = false := by native_decide

/-- n = 12, planted stream seed 1112, first 29 clauses (α ≈ 2.4):
69 solutions in 5 clusters with two independent unfilled cycles. -/
def planted1112m29 : String :=
  r#"{"version":1,"id":"n12_planted_s1112_m29","n":12,"clauses":[[-2,5,-9],[-6,10,-12],[-2,-11,-12],[1,4,7],[-3,-8,-12],[-8,9,-12],[2,8,9],[-6,7,10],[-1,-4,11],[5,-6,-11],[-2,9,12],[1,4,-11],[-7,9,12],[5,8,-10],[-1,8,12],[1,9,12],[-2,-3,5],[-5,-9,-11],[-9,11,12],[4,-6,-7],[10,11,12],[-7,10,-12],[-1,-2,-7],[2,-6,-9],[-1,-3,7],[-5,-8,10],[-2,-5,9],[6,-11,-12],[3,5,-11]],"claim":{"n_solutions":69,"beta0":5,"beta1":2,"beta2":0},"beta0":{"parent":[0,0,0,1,4,4,4,9,5,8,1,10,3,12,6,7,8,9,18,19,20,25,27,20,23,33,34,35,36,20,53,23,24,46,47,48,49,32,34,36,41,31,40,40,41,42,40,42,43,45,47,49,29,62,31,32,33,34,37,38,61,52,60,40,41,42,46,47,50],"depth":[0,1,1,2,0,1,1,4,2,3,2,3,3,4,2,5,3,4,0,0,0,8,9,1,2,7,8,8,9,1,7,2,3,6,7,7,8,4,8,9,4,3,5,5,4,6,5,6,6,7,7,8,2,6,3,4,7,8,5,9,4,3,5,5,4,6,6,7,8]},"rank_d1":{"rank":64,"v":[[0],[1],[2],[3],[0,1,2,4],[5],[6],[7],[8],[6,7,8,9],[10],[11],[12],[8,11,13],[14],[15],[16],[2,3,5,17],[18],[2,3,5,16,18,19],[6,7,8,10,14,20],[11,12,15,21],[13,14,15,22],[23],[24],[25],[26],[27],[28],[29],[30],[31],[32],[25,26,28,33],[34],[35],[36],[25,26,28,32,35,37],[38],[39],[40],[41],[29,30,31,42],[43],[44],[45],[46],[32,34,36,47],[25,26,28,34,38,48],[49],[50],[35,36,39,51],[52],[53],[54],[25,26,28,32,35,38,39,55],[56],[57],[58],[59],[35,36,39,52,57,60],[61],[62],[63],[43,64],[65],[66],[23,26,30,34,43,49,64,67],[68],[69],[70],[71],[32,34,36,49,53,65,67,72],[73],[64,66,69,74],[65,66,71,75],[25,26,28,34,38,49,56,66,67,76],[32,34,35,39,49,58,65,67,71,77],[32,34,36,49,53,78],[25,26,28,34,38,49,56,79],[80],[35,36,39,53,58,81],[52,53,61,82],[83],[25,26,28,32,35,38,39,56,58,84],[57,58,63,85],[35,36,39,52,57,61,63,86],[87],[23,24,30,40,44,88],[89],[26,27,34,41,50,90],[91],[29,30,31,44,46,92],[43,44,70,93],[45,46,59,94],[32,34,36,50,54,95],[49,50,80,96],[52,54,62,97],[53,54,83,98],[61,62,87,99],[89,100],[23,24,26,27,30,34,40,41,43,49,64,67,89,91,100,101],[23,24,30,40,43,64,68,89,100,102],[23,24,30,40,43,70,89,103],[26,27,34,41,49,80,91,104],[64,68,70,105],[65,68,73,106],[67,68,80,107],[32,34,36,49,53,65,67,73,83,108],[32,34,36,49,53,80,83,109],[52,53,61,83,87,110]]},"rank_d2":{"rank":45,"v":[[0],[1],[2],[3],[4],[5],[6],[7],[8],[9],[10],[11],[12],[13],[14],[15],[16],[9,10,11,12,13,17],[18],[19],[20],[21],[22],[23],[24],[25],[26],[27],[28],[29],[30],[31],[32],[18,33],[19,34],[35],[36],[37],[23,38],[39],[9,10,11,12,13,18,19,23,27,32,33,34,38,40],[9,10,11,12,13,18,19,23,27,41],[42],[22,23,24,28,29,43],[44],[45],[46],[18,20,21,26,42,47],[24,25,26,30,44,48],[35,45,49],[35,37,45,46,49,50],[33,36,37,39,42,51]]},"rank_d3":{"rank":7,"v":[[0],[1],[2],[3],[4],[1,5],[6]]},"h1":{"cycles":[[23,24,30,40,44,88],[26,27,34,41,50,90]],"cocycles":[[23],[25,26]]}}"#

theorem planted1112m29_betti : verifiesAs planted1112m29 69 5 2 0 = true := by native_decide

end TopologyLab.Examples
