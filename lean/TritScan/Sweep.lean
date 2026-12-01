import Init

namespace TritScan

/-- A conservative-advancement step: current gap and proposed step. -/
structure SweepStep where
  gap : Int
  step : Int
  deriving Repr, DecidableEq

/-- A step is safe when it does not advance past the current gap. -/
def SweepStep.Safe (s : SweepStep) : Prop :=
  0 < s.gap ∧ s.step ≤ s.gap

/-- Safe conservative advancement never crosses the gap. -/
theorem SweepStep.safe_step_does_not_cross (s : SweepStep) (h : s.Safe) :
    0 ≤ s.gap - s.step := by
  rcases h with ⟨hgap, hstep⟩
  omega

/-- Time-of-impact expressed in integer ticks (or a scaled integer time). -/
structure Toi where
  value : Int
  dt : Int
  deriving Repr, DecidableEq

/-- TOI is inside the query interval. -/
def Toi.InRange (t : Toi) : Prop :=
  0 ≤ t.value ∧ t.value ≤ t.dt

theorem Toi.in_range_nonneg (t : Toi) (h : t.InRange) : 0 ≤ t.value := by
  exact h.1

theorem Toi.in_range_le_dt (t : Toi) (h : t.InRange) : t.value ≤ t.dt := by
  exact h.2

end TritScan
