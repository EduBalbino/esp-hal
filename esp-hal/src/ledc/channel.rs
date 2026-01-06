//! # LEDC Channel
//!
//! Channel configuration with compile-time validation via const generics and typestates.
//! ESP32-S3 only, no fade support.

use core::marker::PhantomData;

use super::{
    LedcClockSource,
    LowSpeed,
    duty::Duty,
    sealed::{ValidChannel, ValidDutyBits, ValidTimer},
    timer::{Configured, Timer},
};
use crate::{
    gpio::{OutputSignal, interconnect::PeripheralOutput},
    peripherals::LEDC,
};

#[cfg(feature = "ledc-iram-safe")]
use procmacros::ram;

// ============================================================================
// Channel typestates
// ============================================================================

/// Channel is not attached to a timer.
pub struct Unattached;

/// Channel is attached to a timer with the given configuration.
pub struct Attached<const TIM: u8, CS, const FREQ_HZ: u32, const DUTY_BITS: u8>
where
    (): ValidTimer<TIM> + ValidDutyBits<DUTY_BITS>,
{
    _cs: PhantomData<CS>,
}

// ============================================================================
// Channel struct
// ============================================================================

/// LEDC Channel with compile-time configuration.
///
/// The `output_pin` is wrapped in `Option` to allow safe ownership transfer
/// during state transitions (e.g., `attach()`). This avoids unsafe `ptr::read`
/// patterns when moving fields out of a type with a `Drop` impl.
pub struct Channel<'d, const CH: u8, SPEED, STATE>
where
    (): ValidChannel<CH>,
{
    // Option allows safe .take() during attach() to transfer ownership
    // without needing ManuallyDrop + ptr::read
    output_pin: Option<crate::gpio::interconnect::OutputSignal<'d>>,
    _speed: PhantomData<SPEED>,
    _state: PhantomData<STATE>,
}

impl<'d, const CH: u8> Channel<'d, CH, LowSpeed, Unattached>
where
    (): ValidChannel<CH>,
{
    /// Create a new unattached channel.
    pub fn new(output_pin: impl PeripheralOutput<'d>) -> Self {
        Channel {
            output_pin: Some(output_pin.into()),
            _speed: PhantomData,
            _state: PhantomData,
        }
    }

    /// Attach this channel to a configured timer.
    ///
    /// This programs the channel-to-timer selection and connects the output signal.
    /// Does NOT modify GPIO drive mode (that's the caller's responsibility).
    ///
    /// Consumes `self` and returns an attached channel. The output pin ownership
    /// is safely transferred to the new channel.
    pub fn attach<CS, const FREQ_HZ: u32, const DUTY_BITS: u8, const TIM: u8>(
        mut self,
        _timer: &Timer<'d, TIM, LowSpeed, Configured<CS, FREQ_HZ, DUTY_BITS>>,
    ) -> Channel<'d, CH, LowSpeed, Attached<TIM, CS, FREQ_HZ, DUTY_BITS>>
    where
        CS: LedcClockSource,
        (): ValidTimer<TIM> + ValidDutyBits<DUTY_BITS>,
    {
        // Take ownership of the pin from self.
        // This leaves self.output_pin = None, so Drop won't do hardware cleanup.
        // The pin ownership transfers to the new Channel.
        let pin = self
            .output_pin
            .take()
            .expect("Channel output_pin should always be Some in Unattached state");

        let ledc = LEDC::regs();

        // Set hpoint to 0 and configure channel to use the timer
        let ch = ledc.ch(CH as usize);
        // SAFETY: hpoint is a hardware register field; value 0 is valid.
        ch.hpoint().write(|w| unsafe { w.hpoint().bits(0x0) });
        ch.conf0().modify(|_, w| {
            w.sig_out_en().set_bit();
            // SAFETY: timer_sel accepts values 0-3, validated by ValidTimer<TIM>.
            unsafe { w.timer_sel().bits(TIM) }
        });

        // Start duty without fading
        ch.conf1().write(|w| {
            w.duty_start().set_bit();
            w.duty_inc().set_bit();
            // SAFETY: These are hardware register fields with valid constant values.
            unsafe {
                w.duty_num().bits(0x1);
                w.duty_cycle().bits(0x1);
                w.duty_scale().bits(0x0)
            }
        });

        // Latch configuration
        ch.conf0().modify(|_, w| w.para_up().set_bit());

        // Enable output
        pin.set_output_enable(true);

        // Connect to GPIO matrix using const table (no match needed)
        const SIGNALS: [OutputSignal; 8] = [
            OutputSignal::LEDC_LS_SIG0,
            OutputSignal::LEDC_LS_SIG1,
            OutputSignal::LEDC_LS_SIG2,
            OutputSignal::LEDC_LS_SIG3,
            OutputSignal::LEDC_LS_SIG4,
            OutputSignal::LEDC_LS_SIG5,
            OutputSignal::LEDC_LS_SIG6,
            OutputSignal::LEDC_LS_SIG7,
        ];
        SIGNALS[CH as usize].connect_to(&pin);

        Channel {
            output_pin: Some(pin),
            _speed: PhantomData,
            _state: PhantomData,
        }
    }
}

impl<'d, const CH: u8, const TIM: u8, CS, const FREQ_HZ: u32, const DUTY_BITS: u8>
    Channel<'d, CH, LowSpeed, Attached<TIM, CS, FREQ_HZ, DUTY_BITS>>
where
    CS: LedcClockSource,
    (): ValidChannel<CH> + ValidTimer<TIM> + ValidDutyBits<DUTY_BITS>,
{
    /// Set the duty cycle.
    ///
    /// This is the hot-path: only a shift and MMIO writes, no recomputation.
    #[inline(always)]
    pub fn set_duty(&mut self, duty: Duty<DUTY_BITS>) {
        let hw = duty.raw() << 4;
        set_duty_and_commit::<CH>(hw);
    }

    /// Set duty cycle from a raw u32 value (0..2^DUTY_BITS - 1).
    ///
    /// This bypasses the `Duty` wrapper for cases where the caller manages
    /// their own range guarantees. The value is written directly to hardware.
    #[inline(always)]
    pub fn set_duty_raw(&mut self, duty: u32) {
        let hw = duty << 4;
        set_duty_and_commit::<CH>(hw);
    }

    /// Get the current duty cycle value.
    ///
    /// Reads the hardware register and returns the raw duty value (0..2^DUTY_BITS - 1).
    #[inline(always)]
    pub fn current_duty(&self) -> u32 {
        let ledc = LEDC::regs();
        ledc.ch(CH as usize).duty().read().duty().bits() >> 4
    }
}

// ============================================================================
// Single duty commit primitive (centralized)
// ============================================================================

/// Write duty and commit in a single sequence.
/// This is the ONLY place that writes duty + duty_start + para_up.
#[cfg_attr(feature = "ledc-iram-safe", ram)]
#[inline(always)]
fn set_duty_and_commit<const CH: u8>(duty_shifted: u32)
where
    (): ValidChannel<CH>,
{
    let ledc = LEDC::regs();
    let ch = ledc.ch(CH as usize);

    // Write duty value
    // SAFETY: duty register accepts the shifted duty value.
    ch.duty().write(|w| unsafe { w.duty().bits(duty_shifted) });

    // Start duty (no fade)
    ch.conf1().write(|w| {
        w.duty_start().set_bit();
        w.duty_inc().set_bit();
        // SAFETY: These are hardware register fields with valid constant values.
        unsafe {
            w.duty_num().bits(0x1);
            w.duty_cycle().bits(0x1);
            w.duty_scale().bits(0x0)
        }
    });

    // Latch
    ch.conf0().modify(|_, w| w.para_up().set_bit());
}

// ============================================================================
// Drop implementation (stop PWM and disconnect)
// ============================================================================

impl<'d, const CH: u8, SPEED, STATE> Drop for Channel<'d, CH, SPEED, STATE>
where
    (): ValidChannel<CH>,
{
    fn drop(&mut self) {
        // Only perform hardware cleanup if we still own the pin.
        // If the pin was taken (e.g., during attach()), output_pin is None
        // and we skip cleanup (the new Channel owner will handle it).
        if self.output_pin.is_some() {
            let ledc = LEDC::regs();
            let ch = ledc.ch(CH as usize);

            // Disable signal output
            ch.conf0().modify(|_, w| w.sig_out_en().clear_bit());

            // Stop duty
            ch.conf1().write(|w| w.duty_start().clear_bit());

            // Latch
            ch.conf0().modify(|_, w| w.para_up().set_bit());

            // OutputSignal will be dropped with the channel, disconnecting from GPIO matrix
        }
    }
}

// ============================================================================
// embedded-hal SetDutyCycle implementation
// ============================================================================

mod ehal1 {
    use embedded_hal::pwm::{ErrorKind, ErrorType, SetDutyCycle};

    use super::{Attached, Channel, LowSpeed};
    use crate::ledc::{
        LedcClockSource,
        sealed::{ValidChannel, ValidDutyBits, ValidTimer},
    };

    /// Errors for embedded-hal PWM trait.
    #[derive(Debug, Clone, Copy, PartialEq)]
    #[cfg_attr(feature = "defmt", derive(defmt::Format))]
    pub enum Error {
        /// Other error.
        Other,
    }

    impl embedded_hal::pwm::Error for Error {
        fn kind(&self) -> ErrorKind {
            ErrorKind::Other
        }
    }

    impl<const CH: u8, const TIM: u8, CS, const FREQ_HZ: u32, const DUTY_BITS: u8> ErrorType
        for Channel<'_, CH, LowSpeed, Attached<TIM, CS, FREQ_HZ, DUTY_BITS>>
    where
        CS: LedcClockSource,
        (): ValidChannel<CH> + ValidTimer<TIM> + ValidDutyBits<DUTY_BITS>,
    {
        type Error = Error;
    }

    impl<const CH: u8, const TIM: u8, CS, const FREQ_HZ: u32, const DUTY_BITS: u8> SetDutyCycle
        for Channel<'_, CH, LowSpeed, Attached<TIM, CS, FREQ_HZ, DUTY_BITS>>
    where
        CS: LedcClockSource,
        (): ValidChannel<CH> + ValidTimer<TIM> + ValidDutyBits<DUTY_BITS>,
    {
        fn max_duty_cycle(&self) -> u16 {
            const {
                assert!(
                    DUTY_BITS <= 16,
                    "embedded-hal SetDutyCycle requires DUTY_BITS <= 16"
                )
            };
            ((1u32 << DUTY_BITS) - 1) as u16
        }

        fn set_duty_cycle(&mut self, duty: u16) -> Result<(), Self::Error> {
            let max = self.max_duty_cycle();
            let clamped = if duty > max { max } else { duty };
            self.set_duty_raw(clamped as u32);
            Ok(())
        }
    }
}
