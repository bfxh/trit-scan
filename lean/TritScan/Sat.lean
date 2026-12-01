import Init

namespace TritScan

/-- Projection of two convex shapes onto one SAT axis. -/
structure AxisProjection where
  radiusA : Int
  radiusB : Int
  distance : Int
  deriving Repr, DecidableEq

/-- Overlap on this axis: center distance ≤ sum of projected radii. -/
def AxisProjection.Overlap (p : AxisProjection) : Prop :=
  p.distance ≤ p.radiusA + p.radiusB

theorem AxisProjection.separated_not_overlap (p : AxisProjection)
    (h : p.radiusA + p.radiusB < p.distance) : ¬ p.Overlap := by
  unfold AxisProjection.Overlap
  omega

/-- If a separating axis exists, the pair is not overlapping on that axis. -/
theorem sat_separating_axis_sound (p : AxisProjection)
    (h : p.radiusA + p.radiusB < p.distance) : ¬ p.Overlap :=
  AxisProjection.separated_not_overlap p h

end TritScan
