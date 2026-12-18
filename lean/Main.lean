/-
`lake exe tlabverify <dir-or-file>`

* a file: check one certificate and print the verified Betti numbers;
* a directory with `manifest.json` (from `tlab cert`): check every
  certificate listed there and write `lean_verification.json` next to it
  with one status per certificate ("verified" or the failure reason).
-/
import TopologyLab.Checker

open Lean (Json toJson)
open TopologyLab.Checker

def checkFile (path : System.FilePath) : IO (Except String Claim) := do
  let text ← IO.FS.readFile path
  return (parseCertificate text) >>= check

structure Entry where
  id : String
  file : String
  familyId : Nat
  m : Nat

def manifestEntries (dir : System.FilePath) : IO (Nat × Array Entry) := do
  let text ← IO.FS.readFile (dir / "manifest.json")
  match Json.parse text with
  | .error e => throw (IO.userError s!"manifest: {e}")
  | .ok j =>
    let n := (j.getObjValD "n").getNat?.toOption.getD 0
    match j.getObjValD "certificates" with
    | .arr entries =>
      let mut out := #[]
      for ent in entries do
        let id := (ent.getObjValD "id").getStr?.toOption.getD ""
        let file := (ent.getObjValD "file").getStr?.toOption.getD ""
        let bytes := (ent.getObjValD "bytes").getNat?.toOption.getD 0
        let fid := (ent.getObjValD "family_id").getNat?.toOption.getD 0
        let m := (ent.getObjValD "m").getNat?.toOption.getD 0
        if bytes > 0 then out := out.push { id, file, familyId := fid, m }
      return (n, out)
    | _ => throw (IO.userError "manifest: no certificates array")

/-- Level C (finite claim): over the verified certificates only, the largest
clause count m at which some stream still has cubical β₁ > 0. Every verified
(stream, m') with m' > m* has β₁ = 0. -/
def lastBeta1Positive (verified : Array (Entry × Claim)) : Option Nat :=
  verified.foldl (fun acc (e, c) => if c.beta1 > 0 then some (max (acc.getD 0) e.m) else acc) none

def main (args : List String) : IO UInt32 := do
  match args with
  | [target] =>
    let p : System.FilePath := target
    if ← p.isDir then
      let (n, files) ← manifestEntries p
      let mut statuses : Array Json := #[]
      let mut ok : Nat := 0
      let mut failed : Nat := 0
      let mut verified : Array (Entry × Claim) := #[]
      for ent in files do
        let r ← checkFile (p / ent.file)
        match r with
        | .ok c =>
          ok := ok + 1
          verified := verified.push (ent, c)
          statuses := statuses.push (Json.mkObj [("id", ent.id), ("status", "verified"),
            ("beta0", c.beta0), ("beta1", c.beta1), ("beta2", c.beta2), ("n_solutions", c.n_solutions)])
        | .error e =>
          failed := failed + 1
          statuses := statuses.push (Json.mkObj [("id", ent.id), ("status", s!"failed: {e}")])
          IO.eprintln s!"FAILED {ent.id}: {e}"
      let mStar := lastBeta1Positive verified
      let levelC := match mStar with
        | none => Json.mkObj [("statement", "no verified certificate has beta1 > 0")]
        | some m => Json.mkObj [
            ("statement", s!"for every verified stream prefix with m > {m} clauses (alpha > {m}/{n}), cubical beta1 = 0"),
            ("m_star", m), ("n", n),
            ("streams", (verified.map (·.1.familyId)).toList.eraseDups.length),
            ("verified_prefixes", verified.size)]
      let report := Json.mkObj [("checker", "lean4 TopologyLab.Checker v1"),
        ("verified", ok), ("failed", failed), ("total", files.size),
        ("level_c_beta1_death_upper_bound", levelC), ("results", Json.arr statuses)]
      IO.FS.writeFile (p / "lean_verification.json") report.pretty
      IO.println s!"{ok}/{files.size} certificates verified, {failed} failed"
      return (if failed == 0 then 0 else 1)
    else
      match ← checkFile p with
      | .ok c =>
        IO.println s!"verified: |S|={c.n_solutions} β0={c.beta0} β1={c.beta1} β2={c.beta2}"
        return 0
      | .error e =>
        IO.eprintln s!"FAILED: {e}"
        return 1
  | _ =>
    IO.eprintln "usage: tlabverify <certificate.json | certificate-dir>"
    return 2
