import Init

namespace TritScan

/-- Closed integer interval. -/
structure Interval where
  lo : Int
  hi : Int
  deriving Repr, DecidableEq

/-- Strictly separated intervals: one ends before the other starts. -/
def Interval.Disjoint (a b : Interval) : Prop :=
  a.hi < b.lo ∨ b.hi < a.lo

theorem Interval.disjoint_no_common (a b : Interval) (h : Disjoint a b) :
    ¬ ∃ x : Int, a.lo ≤ x ∧ x ≤ a.hi ∧ b.lo ≤ x ∧ x ≤ b.hi := by
  rintro ⟨x, haL, haH, hbL, hbH⟩
  rcases h with h | h <;> omega

/-- A point is in the interval (inclusive). -/
def Interval.Contains (a : Interval) (x : Int) : Prop :=
  a.lo ≤ x ∧ x ≤ a.hi

theorem Interval.disjoint_no_common' (a b : Interval) (h : Disjoint a b) :
    ¬ ∃ x : Int, a.Contains x ∧ b.Contains x := by
  rintro ⟨x, hxa, hxb⟩
  exact Interval.disjoint_no_common a b h ⟨x, hxa.1, hxa.2, hxb.1, hxb.2⟩

end TritScan
