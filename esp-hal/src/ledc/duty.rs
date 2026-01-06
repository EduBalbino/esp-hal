#![cfg_attr(docsrs, procmacros::doc_replace)]
//! # LEDC Duty Wrapper
//!
//! Typed duty wrapper with compile-time duty bits validation.
//! ESP32-S3 only, duty bits must be 1-14.

use super::sealed::ValidDutyBits;

/// Typed duty wrapper.
///
/// The duty value is in the range `0..=(2^DUTY_BITS - 1)`.
/// Hardware receives `raw << 4`.
///
/// The `DUTY_BITS` parameter is validated at compile time via the `ValidDutyBits`
/// bound, ensuring only valid resolutions (1-14 for ESP32-S3) can be used.
///
/// All constructors are safe - either clamping or accepting only valid inputs.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Duty<const DUTY_BITS: u8>(u32)
where
    (): ValidDutyBits<DUTY_BITS>;

impl<const DUTY_BITS: u8> Duty<DUTY_BITS>
where
    (): ValidDutyBits<DUTY_BITS>,
{
    /// Maximum duty value for this resolution.
    pub const MAX: u32 = (1u32 << DUTY_BITS) - 1;

    /// Minimum duty value (always 0).
    pub const MIN: u32 = 0;

    /// Create a new duty value, clamping to MAX if necessary.
    ///
    /// This is the primary constructor. Values above MAX are clamped to MAX.
    #[inline(always)]
    pub const fn new(raw: u32) -> Self {
        if raw > Self::MAX {
            Self(Self::MAX)
        } else {
            Self(raw)
        }
    }

    /// Create a duty value representing 0% (fully off).
    #[inline(always)]
    pub const fn zero() -> Self {
        Self(0)
    }

    /// Create a duty value representing 100% (fully on).
    #[inline(always)]
    pub const fn full() -> Self {
        Self(Self::MAX)
    }

    /// Create a duty value representing 50%.
    #[inline(always)]
    pub const fn half() -> Self {
        Self(Self::MAX >> 1)
    }

    /// Get the raw duty value.
    #[inline(always)]
    pub const fn raw(self) -> u32 {
        self.0
    }
}
