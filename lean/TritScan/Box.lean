import TritScan.Interval

namespace TritScan

/-- Axis-aligned integer box. -/
structure Box3 where
  x : Interval
  y : Interval
  z : Interval
  deriving Repr, DecidableEq

/-- Boxes are disjoint when at least one axis interval is disjoint. -/
def Box3.Disjoint (a b : Box3) : Prop :=
  Interval.Disjoint a.x b.x ∨
  Interval.Disjoint a.y b.y ∨
  Interval.Disjoint a.z b.z

/-- Inclusive point containment. -/
def Box3.Contains (a : Box3) (p : Int × Int × Int) : Prop :=
  a.x.Contains p.1 ∧ a.y.Contains p.2.1 ∧ a.z.Contains p.2.2

theorem Box3.disjoint_no_common (a b : Box3) (h : Disjoint a b) :
    ¬ ∃ p : Int × Int × Int, a.Contains p ∧ b.Contains p := by
  rintro ⟨⟨x, y, z⟩, ⟨hax, hay, haz⟩, ⟨hbx, hby, hbz⟩⟩
  rcases h with hx | hy | hz
  · exact Interval.disjoint_no_common' a.x b.x hx ⟨x, hax, hbx⟩
  · exact Interval.disjoint_no_common' a.y b.y hy ⟨y, hay, hby⟩
  · exact Interval.disjoint_no_common' a.z b.z hz ⟨z, haz, hbz⟩

end TritScan
