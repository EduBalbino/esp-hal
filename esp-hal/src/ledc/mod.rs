#![cfg_attr(docsrs, procmacros::doc_replace)]
//! # LED Controller (LEDC)
//!
//! ## Overview
//!
//! The LEDC peripheral is primarily designed to control the intensity of LEDs,
//! although it can also be used to generate PWM signals for other purposes. It
//! has multiple channels which can generate independent waveforms that can be
//! used, for example, to drive RGB LED devices.
//!
//! ## Configuration
//!
//! This implementation targets ESP32-S3 only (LowSpeed mode) with compile-time
//! validation of all parameters via const generics and typestates.
//!
//! ## Implementation State
//! - Source clock selection is not supported (APB clock only)
//! - Interrupts are not supported
//! - Fading is not supported

use crate::{
    peripherals::LEDC,
    system::{Peripheral as PeripheralEnable, PeripheralClockControl},
};

pub mod channel;
pub mod duty;
pub mod timer;

// ============================================================================
// Sealed traits for type-level validation (ESP32-S3 specific)
// ============================================================================

pub(crate) mod sealed {
    /// Marker trait for valid channel numbers (0-7 on ESP32-S3).
    pub trait ValidChannel<const CH: u8> {}

    /// Marker trait for valid timer numbers (0-3 on ESP32-S3).
    pub trait ValidTimer<const TIM: u8> {}

    /// Marker trait for valid duty bit resolutions (1-14 on ESP32-S3).
    pub trait ValidDutyBits<const BITS: u8> {}

    // Implement ValidChannel for 0..=7
    impl ValidChannel<0> for () {}
    impl ValidChannel<1> for () {}
    impl ValidChannel<2> for () {}
    impl ValidChannel<3> for () {}
    impl ValidChannel<4> for () {}
    impl ValidChannel<5> for () {}
    impl ValidChannel<6> for () {}
    impl ValidChannel<7> for () {}

    // Implement ValidTimer for 0..=3
    impl ValidTimer<0> for () {}
    impl ValidTimer<1> for () {}
    impl ValidTimer<2> for () {}
    impl ValidTimer<3> for () {}

    // Implement ValidDutyBits for 1..=14
    impl ValidDutyBits<1> for () {}
    impl ValidDutyBits<2> for () {}
    impl ValidDutyBits<3> for () {}
    impl ValidDutyBits<4> for () {}
    impl ValidDutyBits<5> for () {}
    impl ValidDutyBits<6> for () {}
    impl ValidDutyBits<7> for () {}
    impl ValidDutyBits<8> for () {}
    impl ValidDutyBits<9> for () {}
    impl ValidDutyBits<10> for () {}
    impl ValidDutyBits<11> for () {}
    impl ValidDutyBits<12> for () {}
    impl ValidDutyBits<13> for () {}
    impl ValidDutyBits<14> for () {}
}

// ============================================================================
// Speed modes
// ============================================================================

/// Low-speed mode marker (ESP32-S3 only supports low-speed).
#[derive(Clone, Copy)]
pub struct LowSpeed;

/// Trait for speed modes.
pub trait Speed {
    /// Maximum duty bits supported by this speed mode.
    const MAX_DUTY_BITS: u8;
}

impl Speed for LowSpeed {
    const MAX_DUTY_BITS: u8 = 14;
}

// ============================================================================
// Clock sources (type-level)
// ============================================================================

/// Trait for LEDC clock sources at the type level.
pub trait LedcClockSource {
    /// Clock frequency in Hz.
    const HZ: u32;
    /// Tick selector value for hardware register.
    const TICK_SEL: bool;
}

/// APB clock source (80 MHz on ESP32-S3).
pub struct ApbClk;

impl LedcClockSource for ApbClk {
    const HZ: u32 = 80_000_000;
    const TICK_SEL: bool = false; // APB clock
}

// ============================================================================
// Global slow clock source
// ============================================================================

/// Global slow clock source.
#[derive(PartialEq, Eq, Copy, Clone, Debug)]
pub enum LSGlobalClkSource {
    /// APB clock.
    APBClk,
}

// ============================================================================
// LEDC peripheral owner
// ============================================================================

/// LEDC (LED PWM Controller) peripheral.
pub struct Ledc<'d> {
    _instance: LEDC<'d>,
}

impl<'d> Ledc<'d> {
    /// Create a new LEDC peripheral instance.
    pub fn new(_instance: LEDC<'d>) -> Self {
        if PeripheralClockControl::enable(PeripheralEnable::Ledc) {
            PeripheralClockControl::reset(PeripheralEnable::Ledc);
        }
        Ledc { _instance }
    }

    /// Set global slow clock source.
    pub fn set_global_slow_clock(&mut self, clock_source: LSGlobalClkSource) {
        let ledc = LEDC::regs();
        match clock_source {
            LSGlobalClkSource::APBClk => {
                ledc.conf().write(|w| unsafe { w.apb_clk_sel().bits(1) });
            }
        }
        ledc.timer(0).conf().modify(|_, w| w.para_up().set_bit());
    }

    /// Get a timer handle (timer 0-3).
    ///
    /// The timer number is validated at compile time via the `ValidTimer` bound.
    pub fn timer<const TIM: u8>(&self) -> timer::Timer<'d, TIM, LowSpeed, timer::Unconfigured>
    where
        (): sealed::ValidTimer<TIM>,
    {
        timer::Timer::new()
    }

    /// Get a channel handle (channel 0-7).
    ///
    /// The channel number is validated at compile time via the `ValidChannel` bound.
    pub fn channel<const CH: u8>(
        &self,
        output_pin: impl crate::gpio::interconnect::PeripheralOutput<'d>,
    ) -> channel::Channel<'d, CH, LowSpeed, channel::Unattached>
    where
        (): sealed::ValidChannel<CH>,
    {
        channel::Channel::new(output_pin)
    }
}
