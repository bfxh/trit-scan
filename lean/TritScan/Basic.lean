import Init

namespace TritScan

/-- K3 verdict used by the scanner. -/
inductive Verdict where
  | pass
  | fail
  | unknown
  deriving Repr, DecidableEq

namespace Verdict

/-- Kleene conjunction: Fail dominates, then Unknown, then Pass. -/
def and : Verdict → Verdict → Verdict
  | .fail, _ => .fail
  | _, .fail => .fail
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .pass, .pass => .pass

@[simp] theorem fail_and (v : Verdict) : Verdict.and .fail v = .fail := by
  cases v <;> rfl

@[simp] theorem and_fail (v : Verdict) : Verdict.and v .fail = .fail := by
  cases v <;> rfl

@[simp] theorem unknown_and_pass : Verdict.and .unknown .pass = .unknown := rfl

@[simp] theorem pass_and_unknown : Verdict.and .pass .unknown = .unknown := rfl

theorem unknown_and_pass_not_pass : Verdict.and .unknown .pass ≠ .pass := by
  decide

end Verdict

end TritScan
