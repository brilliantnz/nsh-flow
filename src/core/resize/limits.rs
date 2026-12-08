//! The size limits of a node resize, in flow points.
//!
//! Only the constructors build one, so an unusable number never reaches the
//! math: a negative or non-finite minimum falls back to the default, a
//! negative or non-finite maximum means no limit, and a maximum below the
//! minimum takes the minimum.

use super::DEFAULT_MIN_SIZE;

/// The size limits of a resize, in flow points.
///
/// Only [`ResizeLimits::new`] and [`ResizeLimits::resolve`] build one, so an
/// unusable number (negative, non-finite) never reaches the math: a negative
/// or non-finite minimum falls back to [`DEFAULT_MIN_SIZE`], a negative or
/// non-finite maximum means no limit, and a maximum below the minimum takes
/// the minimum.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResizeLimits {
    /// The smallest width, at least zero.
    min_width: f64,

    /// The smallest height, at least zero.
    min_height: f64,

    /// The largest width, or infinity.
    max_width: f64,

    /// The largest height, or infinity.
    max_height: f64,
}

impl Default for ResizeLimits {
    /// The reference's defaults: ten points on each side, no maximum.
    fn default() -> Self {
        Self {
            min_width: DEFAULT_MIN_SIZE,
            min_height: DEFAULT_MIN_SIZE,
            max_width: f64::INFINITY,
            max_height: f64::INFINITY,
        }
    }
}

impl ResizeLimits {
    /// The limits `min_width` × `min_height` to `max_width` × `max_height`,
    /// with unusable numbers resolved the way [`ResizeLimits::resolve`]
    /// resolves them.
    #[must_use]
    pub fn new(min_width: f64, min_height: f64, max_width: f64, max_height: f64) -> Self {
        Self::resolve(
            Some(min_width),
            Some(min_height),
            Some(max_width),
            Some(max_height),
        )
    }

    /// The limits an app asks for, with absent or unusable values replaced
    /// by the defaults.
    #[must_use]
    pub fn resolve(
        min_width: Option<f64>,
        min_height: Option<f64>,
        max_width: Option<f64>,
        max_height: Option<f64>,
    ) -> Self {
        let min_width = minimum(min_width);
        let min_height = minimum(min_height);

        Self {
            min_width,
            min_height,
            max_width: maximum(max_width, min_width),
            max_height: maximum(max_height, min_height),
        }
    }

    /// The smallest width.
    #[must_use]
    pub fn min_width(self) -> f64 {
        self.min_width
    }

    /// The smallest height.
    #[must_use]
    pub fn min_height(self) -> f64 {
        self.min_height
    }

    /// The largest width, or infinity.
    #[must_use]
    pub fn max_width(self) -> f64 {
        self.max_width
    }

    /// The largest height, or infinity.
    #[must_use]
    pub fn max_height(self) -> f64 {
        self.max_height
    }
}

/// A minimum: a negative or non-finite request keeps the default.
fn minimum(request: Option<f64>) -> f64 {
    match request {
        Some(value) if value.is_finite() && value >= 0.0 => value,
        _ => DEFAULT_MIN_SIZE,
    }
}

/// A maximum: a negative or non-finite request means no limit, and a maximum
/// below `min` takes the minimum.
fn maximum(request: Option<f64>, min: f64) -> f64 {
    match request {
        Some(value) if value.is_finite() && value >= 0.0 => value.max(min),
        _ => f64::INFINITY,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unusable_limits_fall_back_to_the_defaults() {
        let limits = ResizeLimits::new(f64::NAN, -5.0, -1.0, f64::INFINITY);

        assert_eq!(limits.min_width(), DEFAULT_MIN_SIZE);
        assert_eq!(limits.min_height(), DEFAULT_MIN_SIZE);
        assert_eq!(limits.max_width(), f64::INFINITY);
        assert_eq!(limits.max_height(), f64::INFINITY);

        let reversed = ResizeLimits::new(20.0, 30.0, 10.0, 15.0);
        assert_eq!(reversed.max_width(), 20.0);
        assert_eq!(reversed.max_height(), 30.0);
    }
}
