/-
Level B: certificate checker.

Given a certificate (JSON, produced by `tlab cert`), this checker
* recomputes S(φ) by brute force over all 2^n assignments from the clauses,
* rebuilds every cell of the induced cubical complex K(φ) up to dimension 3
  in the canonical order (vertices ascending; k-cells by base ascending, then
  free mask ascending as a natural number),
* rebuilds the boundary matrices ∂₁, ∂₂, ∂₃ over GF(2),
* checks the witnesses: rank certificates (R = D·V with V unitriangular and
  pairwise distinct lows of the nonzero columns of R), the β₀ spanning
  forest, and the H₁ generators (cycles + dual cocycles with identity pairing),
* and derives β_k = (#k-cells − rank ∂_k) − rank ∂_{k+1}, which must equal
  the claimed values.

Nothing in the certificate is trusted except as a witness that is checked.
The soundness argument of each witness is in `TopologyLab/RankCert.lean`
(rank), `TopologyLab/Graph.lean` (β₀ = connected components) and in the
docstrings below.
-/
import Lean.Data.Json
import Std.Data.HashMap
import Std.Data.HashSet

namespace TopologyLab.Checker

open Lean (Json FromJson fromJson?)

/-- Literal `lit` (±(v+1)) is true under assignment `x` (bit v = variable v+1). -/
@[inline] def litTrue (x : Nat) (lit : Int) : Bool :=
  let bit := (x >>> (lit.natAbs - 1)) % 2 == 1
  if lit > 0 then bit else !bit

def satisfies (x : Nat) (cs : Array (Array Int)) : Bool :=
  cs.all fun c => c.any (litTrue x)

/-- All satisfying assignments in ascending order, by brute force. -/
def solutions (n : Nat) (cs : Array (Array Int)) : Array Nat := Id.run do
  let mut out := #[]
  for x in [0:2^n] do
    if satisfies x cs then out := out.push x
  return out

def popcount (x : Nat) : Nat := Id.run do
  let mut c := 0
  let mut y := x
  while y > 0 do
    c := c + y % 2
    y := y / 2
  return c

/-- Every vertex `base ||| t` with `t ⊆ free` is in S (membership array). -/
def allIn (memb : Array Bool) (base free : Nat) : Bool := Id.run do
  let mut sub := free
  let mut ok := true
  let mut go := true
  while go do
    if !(memb.getD (base ||| sub) false) then
      ok := false
      go := false
    else if sub == 0 then
      go := false
    else
      sub := (sub - 1) &&& free
  return ok

/-- The single-bit masks contained in `f`, ascending. -/
def bitsOf (f : Nat) : Array Nat := Id.run do
  let mut out := #[]
  let mut b := 1
  let mut rest := f
  while rest > 0 do
    if rest % 2 == 1 then out := out.push b
    rest := rest / 2
    b := b * 2
  return out

structure Complex where
  vertices : Array Nat
  /-- cells k for k = 0..3, as (base, free) -/
  cells : Array (Array (Nat × Nat))
  /-- bd k j : sorted row indices of the boundary of cell j of dimension k -/
  bd : Array (Array (Array Nat))

def insertionSort (a : Array Nat) : Array Nat := a.qsort (· < ·)

def buildComplex (n : Nat) (sols : Array Nat) : Complex := Id.run do
  let mut memb : Array Bool := Array.replicate (2^n) false
  for x in sols do
    memb := memb.set! x true
  let mut cells : Array (Array (Nat × Nat)) := #[sols.map (fun x => (x, 0))]
  let mut index : Array (Std.HashMap (Nat × Nat) Nat) := #[]
  let mut idx0 : Std.HashMap (Nat × Nat) Nat := {}
  for i in [0:sols.size] do
    idx0 := idx0.insert (sols[i]!, 0) i
  index := index.push idx0
  let mut bd : Array (Array (Array Nat)) := #[#[]]
  for k in [1:4] do
    let masks := (List.range (2^n)).filter (fun f => popcount f == k)
    let mut ck : Array (Nat × Nat) := #[]
    let mut ik : Std.HashMap (Nat × Nat) Nat := {}
    for x in sols do
      for f in masks do
        if x &&& f == 0 && allIn memb x f then
          ik := ik.insert (x, f) ck.size
          ck := ck.push (x, f)
    let prev := index[k-1]!
    let mut bk : Array (Array Nat) := #[]
    for (x, f) in ck do
      let mut col : Array Nat := #[]
      for d in bitsOf f do
        col := col.push (prev.getD (x, f - d) 0)
        col := col.push (prev.getD (x ||| d, f - d) 0)
      bk := bk.push (insertionSort col)
    cells := cells.push ck
    index := index.push ik
    bd := bd.push bk
  return { vertices := sols, cells := cells, bd := bd }

/-- Symmetric difference of sorted arrays. -/
def xorSorted (a b : Array Nat) : Array Nat := Id.run do
  let mut out := #[]
  let mut i := 0
  let mut j := 0
  while i < a.size || j < b.size do
    if i < a.size && j < b.size then
      let x := a[i]!
      let y := b[j]!
      if x < y then
        out := out.push x; i := i + 1
      else if y < x then
        out := out.push y; j := j + 1
      else
        i := i + 1; j := j + 1
    else if i < a.size then
      out := out.push a[i]!; i := i + 1
    else
      out := out.push b[j]!; j := j + 1
  return out

def strictlyIncreasing (a : Array Nat) : Bool := Id.run do
  let mut ok := true
  for i in [1:a.size] do
    if a[i-1]! ≥ a[i]! then ok := false
  return ok

/-- Rank certificate check. Returns the rank (number of nonzero R columns) or an error. -/
def checkRank (cols : Array (Array Nat)) (v : Array (Array Nat)) (claimed : Nat) : Except String Nat := do
  if v.size != cols.size then throw s!"V has {v.size} columns, matrix has {cols.size}"
  let mut lows : Std.HashSet Nat := {}
  let mut nonzero := 0
  for j in [0:v.size] do
    let vj := v[j]!
    if vj.back? != some j || !strictlyIncreasing vj then
      throw s!"V column {j} is not unitriangular"
    let mut acc : Array Nat := #[]
    for i in vj do
      if i ≥ cols.size then throw s!"V index {i} out of range"
      acc := xorSorted acc cols[i]!
    match acc.back? with
    | none => pure ()
    | some l =>
      if lows.contains l then throw s!"repeated low {l}"
      lows := lows.insert l
      nonzero := nonzero + 1
  if nonzero != claimed then throw s!"claimed rank {claimed}, certificate gives {nonzero}"
  return nonzero

structure Claim where
  n_solutions : Nat
  beta0 : Nat
  beta1 : Nat
  beta2 : Nat
  deriving FromJson, Repr, BEq

structure RankCert where
  rank : Nat
  v : Array (Array Nat)
  deriving FromJson

structure Beta0Cert where
  parent : Array Nat
  depth : Array Nat
  deriving FromJson

structure H1Basis where
  cycles : Array (Array Nat)
  cocycles : Array (Array Nat)
  deriving FromJson

structure Certificate where
  version : Nat
  id : String
  n : Nat
  clauses : Array (Array Int)
  claim : Claim
  beta0 : Beta0Cert
  rank_d1 : RankCert
  rank_d2 : RankCert
  rank_d3 : RankCert
  h1 : H1Basis
  deriving FromJson

/-- Root of vertex i in the forest (depth strictly decreases along parents). -/
partial def rootOf (parent : Array Nat) (i : Nat) : Nat :=
  let p := parent[i]!
  if p == i then i else rootOf parent p

/-- β₀ witness: a spanning forest of the 1-skeleton. Returns the number of roots.
Soundness: every edge joins vertices of the same tree, and every tree is
connected (parents are adjacent), so trees = connected components. -/
def checkForest (cx : Complex) (b : Beta0Cert) : Except String Nat := do
  let nv := cx.vertices.size
  if b.parent.size != nv || b.depth.size != nv then throw "beta0: wrong length"
  let mut roots := 0
  for i in [0:nv] do
    let p := b.parent[i]!
    if p ≥ nv then throw "beta0: parent out of range"
    if p == i then
      if b.depth[i]! != 0 then throw "beta0: root with nonzero depth"
      roots := roots + 1
    else
      if popcount (cx.vertices[i]! ^^^ cx.vertices[p]!) != 1 then throw s!"beta0: parent of {i} not adjacent"
      if b.depth[i]! != b.depth[p]! + 1 then throw s!"beta0: depth of {i}"
  for col in cx.bd[1]! do
    if rootOf b.parent col[0]! != rootOf b.parent col[1]! then throw "beta0: edge joins two trees"
  return roots

/-- H₁ witness: cycles with zero boundary, closed cocycles, identity pairing.
Soundness: a closed cocycle w vanishes on every boundary ∂₂c (⟨w,∂₂c⟩ = ⟨δw,c⟩ = 0),
so if Σ aᵢ zᵢ = ∂₂c then pairing with w_j gives a_j = 0: the zᵢ are independent in H₁. -/
def checkH1 (cx : Complex) (h : H1Basis) (beta1 : Nat) : Except String Unit := do
  if h.cycles.size != beta1 || h.cocycles.size != beta1 then throw "h1: generator count differs from beta1"
  let e := (cx.cells[1]!).size
  for z in h.cycles do
    let mut acc : Array Nat := #[]
    for x in z do
      if x ≥ e then throw "h1: edge index out of range"
      acc := xorSorted acc (cx.bd[1]!)[x]!
    if acc.size != 0 then throw "h1: cycle with nonzero boundary"
  let sets : Array (Std.HashSet Nat) := h.cocycles.map fun w => w.foldl (fun s x => s.insert x) {}
  for j in [0:h.cocycles.size] do
    let w := h.cocycles[j]!
    let s := sets[j]!
    if s.size != w.size || w.any (· ≥ e) then throw "h1: malformed cocycle"
    for col in cx.bd[2]! do
      if (col.filter s.contains).size % 2 != 0 then throw "h1: cocycle not closed"
    for i in [0:h.cycles.size] do
      let p := ((h.cycles[i]!).filter s.contains).size % 2
      if p != (if i == j then 1 else 0) then throw "h1: pairing is not the identity"
  return ()

/-- Full check. Returns the verified Betti numbers. -/
def check (c : Certificate) : Except String Claim := do
  if c.version != 1 then throw "unsupported certificate version"
  if c.n > 20 then throw "n too large for brute-force enumeration"
  let sols := solutions c.n c.clauses
  let cx := buildComplex c.n sols
  let v := sols.size
  let e := (cx.cells[1]!).size
  let f := (cx.cells[2]!).size
  let r1 ← checkRank (cx.bd[1]!) c.rank_d1.v c.rank_d1.rank
  let r2 ← checkRank (cx.bd[2]!) c.rank_d2.v c.rank_d2.rank
  let r3 ← checkRank (cx.bd[3]!) c.rank_d3.v c.rank_d3.rank
  let roots ← checkForest cx c.beta0
  let beta0 := v - r1
  if roots != beta0 then throw s!"forest has {roots} roots but v - rank ∂₁ = {beta0}"
  let beta1 := (e - r1) - r2
  let beta2 := (f - r2) - r3
  checkH1 cx c.h1 beta1
  let got : Claim := { n_solutions := v, beta0 := beta0, beta1 := beta1, beta2 := beta2 }
  if got != c.claim then throw s!"claim {repr c.claim} differs from verified {repr got}"
  return got

def parseCertificate (text : String) : Except String Certificate := do
  let j ← Json.parse text
  fromJson? j

end TopologyLab.Checker
