//! Shared, refresh-rate-independent motion math. No renderer or shell policy.
//!
//! Samples use seconds and units/second on a monotonic session timeline.
//! Retargeting preserves both position and velocity. A caller may sample the
//! same trajectory for several outputs without advancing shared mutable state.
#![forbid(unsafe_code)]

use std::{error::Error, fmt, time::Duration};

/// Finite physical parameters. Limits exclude numerically pathological values
/// while allowing far more variation than desktop interaction needs.
#[derive(Clone, Copy, Debug)]
pub struct SpringConfig {
    mass: f64,
    stiffness: f64,
    damping: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub value: f64,
    pub velocity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionError {
    InvalidParameters,
    OutOfRange,
    TimeWentBackwards,
}

impl fmt::Display for MotionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidParameters => {
                "spring parameters must be finite and within 0.000001..=1000000"
            }
            Self::OutOfRange => "motion values must be finite and within +/-1000000000000",
            Self::TimeWentBackwards => "retarget timestamp precedes the current motion segment",
        })
    }
}
impl Error for MotionError {}

impl SpringConfig {
    pub fn new(mass: f64, stiffness: f64, damping: f64) -> Result<Self, MotionError> {
        if [mass, stiffness, damping]
            .iter()
            .any(|p| !p.is_finite() || !(1e-6..=1e6).contains(p))
        {
            return Err(MotionError::InvalidParameters);
        }
        Ok(Self {
            mass,
            stiffness,
            damping,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    config: SpringConfig,
    initial: Sample,
    target: f64,
    epoch: Duration,
}

fn valid_value(value: f64) -> bool {
    value.is_finite() && value.abs() <= 1e12
}

impl Spring {
    pub fn new(
        config: SpringConfig,
        initial: Sample,
        target: f64,
        epoch: Duration,
    ) -> Result<Self, MotionError> {
        if ![initial.value, initial.velocity, target]
            .into_iter()
            .all(valid_value)
        {
            return Err(MotionError::OutOfRange);
        }
        Ok(Self {
            config,
            initial,
            target,
            epoch,
        })
    }

    /// Evaluate the exact damped oscillator solution, without Euler integration.
    /// An earlier output timestamp clamps to the segment's initial sample.
    pub fn sample(&self, now: Duration) -> Sample {
        let time = now.saturating_sub(self.epoch).as_secs_f64();
        if time == 0. {
            return self.initial;
        }
        let omega_squared = self.config.stiffness / self.config.mass;
        let omega = omega_squared.sqrt();
        let decay = 0.5 * (self.config.damping / self.config.mass);
        let offset = self.initial.value - self.target;
        let velocity = self.initial.velocity;
        let critical = (decay - omega).abs() <= 16. * f64::EPSILON * decay.max(omega);
        let (position, speed) = if critical {
            let linear = velocity + decay * offset;
            let exponential = (-decay * time).exp();
            let displacement = offset + linear * time;
            (
                exponential * displacement,
                exponential * (linear - decay * displacement),
            )
        } else if decay < omega {
            let frequency = (omega_squared - decay * decay).sqrt();
            let sine_weight = (velocity + decay * offset) / frequency;
            let (sine, cosine) = (frequency * time).sin_cos();
            let exponential = (-decay * time).exp();
            let displacement = offset * cosine + sine_weight * sine;
            (
                exponential * displacement,
                exponential
                    * (frequency * (-offset * sine + sine_weight * cosine) - decay * displacement),
            )
        } else {
            let root = (decay * decay - omega_squared).sqrt();
            let fast_rate = -decay - root;
            // Avoid subtracting nearly equal numbers for the slow root.
            let slow_rate = -omega_squared / (decay + root);
            let slow_weight = (velocity - fast_rate * offset) / (slow_rate - fast_rate);
            let fast_weight = offset - slow_weight;
            let slow = slow_weight * (slow_rate * time).exp();
            let fast = fast_weight * (fast_rate * time).exp();
            (slow + fast, slow_rate * slow + fast_rate * fast)
        };
        Sample {
            value: self.target + position,
            velocity: speed,
        }
    }

    /// Begin a new segment at the current sample, retaining momentum.
    /// Invalid input leaves the old trajectory unchanged.
    pub fn retarget(&mut self, now: Duration, target: f64) -> Result<(), MotionError> {
        if now < self.epoch {
            return Err(MotionError::TimeWentBackwards);
        }
        let current = self.sample(now);
        *self = Self::new(self.config, current, target, now)?;
        Ok(())
    }

    /// A reduced/disabled-motion policy may commit the destination immediately.
    pub fn snap(&mut self, now: Duration, target: f64) -> Result<(), MotionError> {
        if now < self.epoch {
            return Err(MotionError::TimeWentBackwards);
        }
        *self = Self::new(
            self.config,
            Sample {
                value: target,
                velocity: 0.,
            },
            target,
            now,
        )?;
        Ok(())
    }

    pub fn is_settled(
        &self,
        now: Duration,
        position_tolerance: f64,
        velocity_tolerance: f64,
    ) -> bool {
        if !position_tolerance.is_finite()
            || position_tolerance <= 0.
            || !velocity_tolerance.is_finite()
            || velocity_tolerance <= 0.
        {
            return false;
        }
        let sample = self.sample(now);
        (sample.value - self.target).abs() <= position_tolerance
            && sample.velocity.abs() <= velocity_tolerance
    }
}

#[cfg(test)]
mod tests;
