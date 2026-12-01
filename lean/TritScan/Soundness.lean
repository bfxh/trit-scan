import TritScan.Basic
import TritScan.Box
import TritScan.Sat
import TritScan.Sweep

namespace TritScan

/-- The summary theorem set checked by CI. -/
theorem soundness_summary :
    (Verdict.and .unknown .pass ≠ .pass) ∧
    (∀ (a b : Box3), Box3.Disjoint a b → ¬ ∃ p, Box3.Contains a p ∧ Box3.Contains b p) ∧
    (∀ (p : AxisProjection), p.radiusA + p.radiusB < p.distance → ¬ p.Overlap) ∧
    (∀ (s : SweepStep), s.Safe → 0 ≤ s.gap - s.step) := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · exact Verdict.unknown_and_pass_not_pass
  · intro a b h
    exact Box3.disjoint_no_common a b h
  · intro p h
    exact AxisProjection.separated_not_overlap p h
  · intro s h
    exact SweepStep.safe_step_does_not_cross s h

end TritScan
