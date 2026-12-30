import Init

namespace TritScan

/-- A conservative-advancement step: current gap and proposed step. -/
structure SweepStep where
  gap : Int
  step : Int
  deriving Repr, DecidableEq

/-- A safe step moves forward or stays put, without crossing the gap. -/
def SweepStep.Safe (s : SweepStep) : Prop :=
  0 < s.gap ∧ 0 ≤ s.step ∧ s.step ≤ s.gap

/-- Safe conservative advancement never crosses the gap. -/
theorem SweepStep.safe_step_does_not_cross (s : SweepStep) (h : s.Safe) :
    0 ≤ s.gap - s.step := by
  obtain ⟨_, _, hstep⟩ := h
  omega

theorem SweepStep.remaining_bounds (s : SweepStep) (h : s.Safe) :
    0 ≤ s.gap - s.step ∧ s.gap - s.step ≤ s.gap := by
  obtain ⟨_, hl, hu⟩ := h
  omega

example : ¬ (SweepStep.mk 1 (-1)).Safe := by
  unfold SweepStep.Safe
  decide

example : (SweepStep.mk 1 1).Safe := by
  unfold SweepStep.Safe
  decide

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

/-- Reject a move past the end, instead of clamping it into a hit. -/
def Toi.advance (t : Toi) (step : Nat) : Option Toi :=
  if t.value + step ≤ t.dt then some { t with value := t.value + step } else none

theorem Toi.advance_in_range (t next : Toi) (step : Nat) (h : t.InRange)
    (ok : t.advance step = some next) : t.value ≤ next.value ∧ next.InRange := by
  unfold Toi.advance at ok
  split at ok
  · cases Option.some.inj ok
    simp only [Toi.InRange] at *
    omega
  · contradiction

end TritScan
