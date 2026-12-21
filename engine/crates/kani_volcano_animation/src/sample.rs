use anyhow::{ensure, Result};
use cgmath::{InnerSpace, Quaternion};

use crate::{AnimationTrack, AnimationValues, Interpolation};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SampledValue {
    Translation([f32; 3]),
    /// Quaternion in glTF order: [x, y, z, w].
    Rotation([f32; 4]),
    Scale([f32; 3]),
}

/// Samples local TRS without advancing time or applying looping.
/// Times outside the track are clamped to the first/last key.
/// Key times must be finite and strictly increasing (validated by the loader).
/// Sampling takes O(log N) time and allocates no memory.
pub fn sample_track(track: &AnimationTrack, time: f32) -> Result<SampledValue> {
    let (a, b, t) = sample_interval(track, time)?;

    // CUBICSPLINE
    if matches!(track.interpolation, Interpolation::CubicSpline) {
        return Ok(match &track.values {
            AnimationValues::Translation(values) =>
                SampledValue::Translation(cubic(values, &track.time, a, b, t)?),
            AnimationValues::Scale(values) =>
                SampledValue::Scale(cubic(values, &track.time, a, b, t)?),
            AnimationValues::Rotation(values) => {
                let q = quaternion(cubic(values, &track.time, a, b, t)?)?;
                SampledValue::Rotation([q.v.x, q.v.y, q.v.z, q.s])
            }
            AnimationValues::Weights { .. } => anyhow::bail!("Use sample_weights for morph tracks"),
        });
    }

    sample_trs(track, a, b, t)
}

fn sample_interval(track: &AnimationTrack, time: f32) -> Result<(usize, usize, f32)> {
    ensure!(time.is_finite(), "Invalid animation time");
    ensure!(!track.time.is_empty(), "Animation track has no keys");

    let next = track.time.partition_point(|&key| key <= time);
    let last = track.time.len() - 1;
    let a = next.saturating_sub(1).min(last);
    // STEP
    let b = if next == 0 || matches!(track.interpolation, Interpolation::Step) {
        a
    } else {
        next.min(last)
    };
    let t = if a == b {
        0.0
    } else {
        let duration = track.time[b] - track.time[a];
        ensure!(duration.is_finite() && duration > 0.0, "Invalid animation key interval");
        (time - track.time[a]) / duration
    };

    Ok((a, b, t))
}

fn sample_trs(track: &AnimationTrack, a: usize, b: usize, t: f32) -> Result<SampledValue> {
    // STEP / LINEAR
    match &track.values {
        AnimationValues::Weights { .. } => anyhow::bail!("Use sample_weights for morph tracks"),
        AnimationValues::Translation(values) | AnimationValues::Scale(values) => {
            ensure!(values.len() == track.time.len(), "Invalid animation value count");
            let value = std::array::from_fn(|i| values[a][i] * (1.0 - t) + values[b][i] * t);
            ensure!(value.iter().all(|v: &f32| v.is_finite()), "Invalid animation value");
            Ok(if matches!(track.values, AnimationValues::Translation(_)) {
                SampledValue::Translation(value)
            } else {
                SampledValue::Scale(value)
            })
        }
        AnimationValues::Rotation(values) => {
            ensure!(values.len() == track.time.len(), "Invalid animation value count");
            blend_rotation(values[a], values[b], t)
        }
    }
}

fn blend_rotation(a: [f32; 4], b: [f32; 4], t: f32) -> Result<SampledValue> {
    let mut q = quaternion(a)?;
    if t != 0.0 {
        let mut end = quaternion(b)?;
        // q and -q describe the same rotation; take the shortest arc.
        if q.dot(end) < 0.0 { end = -end; }
        q = q.slerp(end, t).normalize();
    }
    Ok(SampledValue::Rotation([q.v.x, q.v.y, q.v.z, q.s]))
}

/// Blends matching local properties from the same node. Weight runs from 0 to 1.
pub fn blend_value(from: SampledValue, to: SampledValue, weight: f32) -> Result<SampledValue> {
    use SampledValue::*;
    ensure!((0.0..=1.0).contains(&weight), "Invalid blend weight");
    let lerp = |a: [f32; 3], b: [f32; 3]| -> Result<[f32; 3]> {
        let value = std::array::from_fn(|i| a[i] * (1.0 - weight) + b[i] * weight);
        ensure!(value.iter().all(|v| v.is_finite()), "Invalid animation value");
        Ok(value)
    };
    match (from, to) {
        (Translation(a), Translation(b)) => Ok(Translation(lerp(a, b)?)),
        (Scale(a), Scale(b)) => Ok(Scale(lerp(a, b)?)),
        (Rotation(a), Rotation(b)) => blend_rotation(a, b, weight),
        _ => anyhow::bail!("Animation property mismatch"),
    }
}

/// Writes the blended morph weights into `to` without allocating a new buffer.
pub fn blend_weights(from: &[f32], to: &mut [f32], weight: f32) -> Result<()> {
    ensure!((0.0..=1.0).contains(&weight), "Invalid blend weight");
    ensure!(from.len() == to.len(), "Morph weight count mismatch");
    for (&a, b) in from.iter().zip(to) {
        *b = a * (1.0 - weight) + *b * weight;
        ensure!(b.is_finite(), "Invalid blended morph weight");
    }
    Ok(())
}

/// Samples into an existing weight slice in O(log(keys) + targets), without allocation.
/// Uses the same clamping and validated-key-time contract as sample_track.
pub fn sample_weights(track: &AnimationTrack, time: f32, output: &mut [f32]) -> Result<()> {
    let AnimationValues::Weights { target_count, values } = &track.values else {
        anyhow::bail!("Expected a morph weight track");
    };
    let width = *target_count;
    ensure!(width > 0 && output.len() == width, "Invalid morph output length");
    let cubic = matches!(track.interpolation, Interpolation::CubicSpline);
    let stride = if cubic { 3 } else { 1 };
    ensure!(track.time.len().checked_mul(stride).and_then(|n| n.checked_mul(width)) == Some(values.len()),
        "Invalid morph animation value count");
    let (a, b, t) = sample_interval(track, time)?;
    let start = (a * stride + usize::from(cubic)) * width;
    let end = (b * stride + usize::from(cubic)) * width;
    if a == b || t == 0.0 {
        output.copy_from_slice(&values[start..start + width]);
    } else if cubic {
        let dt = track.time[b] - track.time[a];
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = (t3 - 2.0 * t2 + t) * dt;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = (t3 - t2) * dt;
        for (i, value) in output.iter_mut().enumerate() {
            *value = h00 * values[start + i] + h10 * values[start + width + i]
                + h01 * values[end + i] + h11 * values[end - width + i];
        }
    } else {
        for (i, value) in output.iter_mut().enumerate() {
            *value = values[start + i] * (1.0 - t) + values[end + i] * t;
        }
    }
    ensure!(output.iter().all(|v| v.is_finite()), "Invalid sampled morph weight");
    Ok(())
}

fn cubic<const N: usize>(
    values: &[[f32; N]], times: &[f32], a: usize, b: usize, t: f32,
) -> Result<[f32; N]> {
    ensure!(times.len().checked_mul(3) == Some(values.len()), "Invalid animation value count");
    // Each key stores [in_tangent, value, out_tangent].
    let value = if a == b || t == 0.0 {
        values[3 * a + 1]
    } else {
        let dt = times[b] - times[a];
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = (t3 - 2.0 * t2 + t) * dt;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = (t3 - t2) * dt;
        std::array::from_fn(|i| {
            h00 * values[3 * a + 1][i] + h10 * values[3 * a + 2][i]
                + h01 * values[3 * b + 1][i] + h11 * values[3 * b][i]
        })
    };
    ensure!(value.iter().all(|v| v.is_finite()), "Invalid animation value");
    Ok(value)
}

fn quaternion(value: [f32; 4]) -> Result<Quaternion<f32>> {
    let q = Quaternion::new(value[3], value[0], value[1], value[2]);
    ensure!(q.magnitude2().is_finite() && q.magnitude2() > 0.0, "Invalid animation quaternion");
    Ok(q.normalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blends_matching_properties_and_takes_shortest_arc() {
        use SampledValue::*;
        let a = Translation([0.0; 3]);
        let b = Translation([4.0; 3]);
        assert_eq!(blend_value(a, b, 0.0).unwrap(), a);
        assert_eq!(blend_value(a, b, 1.0).unwrap(), b);
        assert_eq!(blend_value(a, b, 0.25).unwrap(), Translation([1.0; 3]));
        assert_eq!(blend_value(Scale([1.0; 3]), Scale([3.0; 3]), 0.5).unwrap(), Scale([2.0; 3]));
        let identity = Rotation([0.0, 0.0, 0.0, 1.0]);
        let turn = Rotation([0.0, 0.0, -1.0, -1.0]);
        let Rotation(q) = blend_value(identity, turn, 0.5).unwrap() else { panic!() };
        assert!((q[2] - std::f32::consts::FRAC_PI_8.sin()).abs() < 1e-6);
        assert!(blend_value(a, identity, 0.5).is_err());
        assert!(blend_value(a, b, f32::NAN).is_err());
    }

    #[test]
    fn blends_morph_weights_in_place() {
        let mut to = [1.0, 4.0];
        blend_weights(&[-1.0, 2.0], &mut to, 0.25).unwrap();
        assert_eq!(to, [-0.5, 2.5]);
        assert!(blend_weights(&[0.0], &mut to, 0.5).is_err());
        assert!(blend_weights(&[0.0; 2], &mut to, 1.1).is_err());
    }

    #[test]
    fn morph_weights_sample_all_modes_without_clamping_weights() {
        let mut track = AnimationTrack {
            node: 0, time: vec![1.0, 3.0], interpolation: Interpolation::Linear,
            values: AnimationValues::Weights { target_count: 2, values: vec![-1.0, 2.0, 1.0, 4.0] },
        };
        let mut output = [0.0; 2];
        for (time, expected) in [(0.0, [-1.0, 2.0]), (2.0, [0.0, 3.0]), (3.0, [1.0, 4.0]), (9.0, [1.0, 4.0])] {
            sample_weights(&track, time, &mut output).unwrap();
            assert_eq!(output, expected);
        }
        track.interpolation = Interpolation::Step;
        sample_weights(&track, 2.0, &mut output).unwrap();
        assert_eq!(output, [-1.0, 2.0]);
        track.interpolation = Interpolation::CubicSpline;
        track.values = AnimationValues::Weights { target_count: 2, values: vec![
            99.0, 99.0, 0.0, 2.0, 4.0, 0.0,
            -2.0, 0.0, 10.0, 4.0, 99.0, 99.0,
        ] };
        for (time, expected) in [(0.0, [0.0, 2.0]), (2.0, [6.5, 3.0]), (4.0, [10.0, 4.0])] {
            sample_weights(&track, time, &mut output).unwrap();
            assert_eq!(output, expected);
        }
        assert!(sample_weights(&track, f32::NAN, &mut output).is_err());
        assert!(sample_weights(&track, 2.0, &mut [0.0]).is_err());
        if let AnimationValues::Weights { values, .. } = &mut track.values { values.pop(); }
        assert!(sample_weights(&track, 2.0, &mut output).is_err());
        track.time = vec![1.0];
        track.values = AnimationValues::Weights { target_count: 2, values: vec![0.0, 0.0, 0.2, 0.8, 0.0, 0.0] };
        sample_weights(&track, 9.0, &mut output).unwrap();
        assert_eq!(output, [0.2, 0.8]);
    }

    fn translation(interpolation: Interpolation) -> AnimationTrack {
        AnimationTrack { node: 0, time: vec![1.0, 3.0, 4.0], interpolation,
            values: AnimationValues::Translation(vec![[0.0; 3], [10.0; 3], [20.0; 3]]) }
    }

    #[test]
    fn linear_and_step_handle_boundaries_and_exact_keys() {
        for (mode, middle) in [(Interpolation::Linear, 5.0), (Interpolation::Step, 0.0)] {
            let track = translation(mode);
            for (time, value) in [(-1.0, 0.0), (1.0, 0.0), (2.0, middle), (3.0, 10.0), (4.0, 20.0), (8.0, 20.0)] {
                assert_eq!(sample_track(&track, time).unwrap(), SampledValue::Translation([value; 3]));
            }
        }
    }

    #[test]
    fn scale_and_single_key_tracks() {
        let mut track = translation(Interpolation::Linear);
        track.values = AnimationValues::Scale(vec![[1.0; 3], [3.0; 3], [5.0; 3]]);
        assert_eq!(sample_track(&track, 2.0).unwrap(), SampledValue::Scale([2.0; 3]));
        track.time = vec![2.0];
        track.values = AnimationValues::Scale(vec![[3.0; 3]]);
        for time in [-1.0, 2.0, 9.0] {
            assert_eq!(sample_track(&track, time).unwrap(), SampledValue::Scale([3.0; 3]));
        }
    }

    #[test]
    fn rotation_uses_shortest_arc_and_returns_unit_quaternion() {
        let h = std::f32::consts::FRAC_1_SQRT_2;
        // Negative representation of a 90-degree Z rotation.
        let mut track = AnimationTrack { node: 0, time: vec![0.0, 2.0],
            interpolation: Interpolation::Linear,
            values: AnimationValues::Rotation(vec![[0.0, 0.0, 0.0, 1.0], [0.0, 0.0, -h, -h]]) };
        let SampledValue::Rotation(q) = sample_track(&track, 1.0).unwrap() else { panic!() };
        let angle = std::f32::consts::PI / 8.0;
        assert!((q[2] - angle.sin()).abs() < 1.0e-6);
        assert!((q[3] - angle.cos()).abs() < 1.0e-6);
        assert!((q.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1.0e-6);
        track.interpolation = Interpolation::Step;
        assert_eq!(sample_track(&track, 1.0).unwrap(), SampledValue::Rotation([0.0, 0.0, 0.0, 1.0]));
        track.interpolation = Interpolation::Linear;
        track.values = AnimationValues::Rotation(vec![[0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, -1.0]]);
        assert_eq!(sample_track(&track, 1.0).unwrap(), SampledValue::Rotation([0.0, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn cubic_vectors_scale_tangents_by_key_interval_and_clamp_to_values() {
        for scale in [false, true] {
            let values = vec![[99.0; 3], [0.0; 3], [4.0; 3], [-2.0; 3], [10.0; 3], [99.0; 3]];
            let mut track = AnimationTrack { node: 0, time: vec![1.0, 3.0],
                interpolation: Interpolation::CubicSpline,
                values: if scale { AnimationValues::Scale(values) } else { AnimationValues::Translation(values) } };
            for (time, expected) in [(-1.0, 0.0), (1.0, 0.0), (1.5, 2.875), (2.0, 6.5), (3.0, 10.0), (8.0, 10.0)] {
                let expected = if scale { SampledValue::Scale([expected; 3]) }
                    else { SampledValue::Translation([expected; 3]) };
                assert_eq!(sample_track(&track, time).unwrap(), expected);
            }
            track.time = vec![1.0];
            track.values = AnimationValues::Translation(vec![[99.0; 3], [7.0; 3], [99.0; 3]]);
            for time in [-1.0, 1.0, 8.0] {
                assert_eq!(sample_track(&track, time).unwrap(), SampledValue::Translation([7.0; 3]));
            }
        }
    }

    #[test]
    fn cubic_rotation_preserves_signs_and_normalizes_only_the_result() {
        let h = std::f32::consts::FRAC_1_SQRT_2;
        let mut track = AnimationTrack { node: 0, time: vec![0.0, 2.0],
            interpolation: Interpolation::CubicSpline,
            values: AnimationValues::Rotation(vec![
                [0.0; 4], [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 2.0, 0.0],
                [0.0; 4], [0.0, 0.0, h, -h], [0.0; 4],
            ]) };
        let SampledValue::Rotation(q) = sample_track(&track, 1.0).unwrap() else { panic!() };
        // At the midpoint: value weights = 1/2, outgoing tangent weight = dt/8.
        let z = 0.5 * h + 0.5;
        let w = 0.5 - 0.5 * h;
        let length = (z * z + w * w).sqrt();
        assert!((q[2] - z / length).abs() < 1.0e-6);
        assert!((q[3] - w / length).abs() < 1.0e-6);
        let SampledValue::Rotation(end) = sample_track(&track, 3.0).unwrap() else { panic!() };
        assert!((end[2] - h).abs() < 1.0e-6 && (end[3] + h).abs() < 1.0e-6);
        // A zero quaternion must return an error rather than NaNs.
        track.values = AnimationValues::Rotation(vec![
            [0.0; 4], [0.0, 0.0, 0.0, 1.0], [0.0; 4],
            [0.0; 4], [0.0, 0.0, 0.0, -1.0], [0.0; 4],
        ]);
        assert!(sample_track(&track, 1.0).is_err());
    }

    #[test]
    fn rejects_invalid_input_and_value_counts() {
        assert!(sample_track(&AnimationTrack::default(), 0.0).is_err());
        let mut track = translation(Interpolation::Linear);
        assert!(sample_track(&track, f32::NAN).is_err());
        assert!(sample_track(&track, f32::INFINITY).is_err());
        track.values = AnimationValues::Scale(vec![]);
        assert!(sample_track(&track, 2.0).is_err());
        track.values = AnimationValues::Rotation(vec![[0.0; 4]; 3]);
        assert!(sample_track(&track, 2.0).is_err());
        assert!(sample_track(&translation(Interpolation::CubicSpline), 2.0).is_err());
    }
}
