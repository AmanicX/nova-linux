use super::*;

fn spring(damping: f64) -> Spring {
    Spring::new(
        SpringConfig::new(1., 100., damping).unwrap(),
        Sample {
            value: 0.,
            velocity: 0.,
        },
        1.,
        Duration::ZERO,
    )
    .unwrap()
}

#[test]
fn all_damping_regimes_preserve_the_initial_sample_and_converge() {
    for damping in [10., 20., 40.] {
        let spring = spring(damping);
        assert_eq!(
            spring.sample(Duration::ZERO),
            Sample {
                value: 0.,
                velocity: 0.
            }
        );
        assert!(spring.is_settled(Duration::from_secs(10), 1e-6, 1e-6));
    }
}

#[test]
fn retarget_is_continuous_in_position_and_velocity() {
    for damping in [10., 20., 40.] {
        let mut spring = spring(damping);
        for (millis, target) in [(73, 0.), (101, 1.), (149, -2.), (180, 1.)] {
            let time = Duration::from_millis(millis);
            let before = spring.sample(time);
            spring.retarget(time, target).unwrap();
            assert_eq!(before, spring.sample(time));
        }
        assert!(spring.is_settled(Duration::from_secs(10), 1e-6, 1e-6));
    }
}

#[test]
fn sampling_at_60_and_144_hertz_does_not_change_the_timeline() {
    let spring = spring(20.);
    for rate in [60, 90, 120, 144, 165, 240] {
        let sampled = spring;
        for frame in 0..rate {
            let _ = sampled.sample(Duration::from_secs_f64(f64::from(frame) / f64::from(rate)));
        }
        assert_eq!(
            spring.sample(Duration::from_millis(250)),
            sampled.sample(Duration::from_millis(250))
        );
    }
}

#[test]
fn analytical_velocity_matches_the_position_derivative() {
    let delta = Duration::from_micros(1);
    for damping in [10., 20., 40.] {
        let spring = spring(damping);
        for time in [0.01, 0.1, 0.4] {
            let time = Duration::from_secs_f64(time);
            let derivative = (spring.sample(time + delta).value
                - spring.sample(time - delta).value)
                / (2. * delta.as_secs_f64());
            assert!((spring.sample(time).velocity - derivative).abs() < 1e-6);
        }
    }
}

#[test]
fn rejects_nonfinite_values_and_invalid_parameters() {
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1., 0., 1e100] {
        assert!(SpringConfig::new(1., invalid, 20.).is_err());
        assert!(SpringConfig::new(invalid, 100., 20.).is_err());
        assert!(SpringConfig::new(1., 100., invalid).is_err());
    }
    let mut spring = spring(20.);
    let before = spring;
    assert_eq!(
        spring.retarget(Duration::from_millis(50), f64::NAN),
        Err(MotionError::OutOfRange)
    );
    assert_eq!(
        spring.sample(Duration::from_millis(100)),
        before.sample(Duration::from_millis(100))
    );
}

#[test]
fn snaps_without_residual_velocity_and_rejects_old_retargets() {
    let mut spring = spring(10.);
    spring.snap(Duration::from_millis(100), 1.).unwrap();
    assert_eq!(
        spring.sample(Duration::from_secs(1)),
        Sample {
            value: 1.,
            velocity: 0.
        }
    );
    assert_eq!(
        spring.retarget(Duration::ZERO, 0.),
        Err(MotionError::TimeWentBackwards)
    );
}

#[test]
fn finite_over_the_supported_parameter_extremes_and_long_pauses() {
    for mass in [1e-6, 1., 1e6] {
        for stiffness in [1e-6, 1., 1e6] {
            for damping in [1e-6, 1., 1e6] {
                let config = SpringConfig::new(mass, stiffness, damping).unwrap();
                let spring = Spring::new(
                    config,
                    Sample {
                        value: -1e12,
                        velocity: 1e12,
                    },
                    1e12,
                    Duration::ZERO,
                )
                .unwrap();
                for time in [
                    Duration::from_nanos(1),
                    Duration::from_secs(1),
                    Duration::MAX,
                ] {
                    let sample = spring.sample(time);
                    assert!(
                        sample.value.is_finite() && sample.velocity.is_finite(),
                        "{config:?} {sample:?}"
                    );
                }
            }
        }
    }
}
