//! # LEDC Timer
//!
//! Timer configuration with compile-time validation via const generics and typestates.
//! ESP32-S3 only, low-speed mode.

use core::marker::PhantomData;

use super::{
    LedcClockSource,
    LowSpeed,
    sealed::{ValidDutyBits, ValidTimer},
};
use crate::peripherals::LEDC;

/// Maximum timer divisor value (Q8.8 format, 18-bit integer part).
const LEDC_TIMER_DIV_NUM_MAX: u64 = 0x3FFFF;

// ============================================================================
// Timer typestates
// ============================================================================

/// Timer is unconfigured.
pub struct Unconfigured;

/// Timer is configured with the given clock source, frequency, and duty bits.
pub struct Configured<CS, const FREQ_HZ: u32, const DUTY_BITS: u8>
where
    (): ValidDutyBits<DUTY_BITS>,
{
    _cs: PhantomData<CS>,
}

// ============================================================================
// Const divisor computation
// ============================================================================

/// Compute divisor in Q8.8 format at compile time.
/// Panics at compile time if divisor is out of valid range.
pub const fn compute_divisor(clock_hz: u32, freq_hz: u32, duty_bits: u8) -> u32 {
    assert!(freq_hz > 0, "LEDC: frequency must be > 0");
    assert!(duty_bits >= 1, "LEDC: duty_bits must be >= 1");
    assert!(
        duty_bits <= 14,
        "LEDC: duty_bits must be <= 14 for ESP32-S3"
    );

    let precision = 1u64 << duty_bits;
    let divisor = ((clock_hz as u64) << 8) / (freq_hz as u64) / precision;

    assert!(
        divisor >= 256,
        "LEDC: frequency too high for given duty resolution. Try reducing frequency or lowering duty_bits."
    );
    assert!(
        divisor <= LEDC_TIMER_DIV_NUM_MAX,
        "LEDC: frequency too low for given duty resolution. Try increasing frequency or raising duty_bits."
    );

    divisor as u32
}

// ============================================================================
// Timer struct
// ============================================================================

/// LEDC Timer with compile-time configuration.
pub struct Timer<'d, const TIM: u8, SPEED, STATE>
where
    (): ValidTimer<TIM>,
{
    _speed: PhantomData<SPEED>,
    _state: PhantomData<STATE>,
    _lifetime: PhantomData<&'d ()>,
}

impl<'d, const TIM: u8> Timer<'d, TIM, LowSpeed, Unconfigured>
where
    (): ValidTimer<TIM>,
{
    /// Create a new unconfigured timer.
    pub(crate) fn new() -> Self {
        Timer {
            _speed: PhantomData,
            _state: PhantomData,
            _lifetime: PhantomData,
        }
    }

    /// Configure the timer with compile-time validated parameters.
    ///
    /// # Type Parameters
    /// - `CS`: Clock source type implementing `LedcClockSource`
    /// - `FREQ_HZ`: Target PWM frequency in Hz (must be > 0)
    /// - `DUTY_BITS`: Duty cycle resolution in bits (1-14 for ESP32-S3)
    ///
    /// Compile-time checks ensure valid parameters (const panic if invalid).
    pub fn configure<CS, const FREQ_HZ: u32, const DUTY_BITS: u8>(
        self,
    ) -> Timer<'d, TIM, LowSpeed, Configured<CS, FREQ_HZ, DUTY_BITS>>
    where
        CS: LedcClockSource,
        (): ValidDutyBits<DUTY_BITS>,
    {
        // Compile-time validation via const panic
        const {
            assert!(FREQ_HZ > 0, "LEDC: frequency must be > 0");
        };

        // Compute divisor (panics at compile time if invalid)
        let divisor = compute_divisor(CS::HZ, FREQ_HZ, DUTY_BITS);

        // Configure hardware
        let ledc = LEDC::regs();
        ledc.timer(TIM as usize).conf().modify(|_, w| unsafe {
            w.tick_sel().bit(CS::TICK_SEL);
            w.rst().clear_bit();
            w.pause().clear_bit();
            w.clk_div().bits(divisor);
            w.duty_res().bits(DUTY_BITS)
        });

        // Latch configuration
        ledc.timer(TIM as usize)
            .conf()
            .modify(|_, w| w.para_up().set_bit());

        Timer {
            _speed: PhantomData,
            _state: PhantomData,
            _lifetime: PhantomData,
        }
    }
}
