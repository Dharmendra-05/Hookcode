//! Seeded mechanism check. Same seed always prints the same rates.
//!
//! About 40% of synthetic learners succeed on the harder format. Both policies
//! then retain with probability 0.84. The rest miss it: fixed teaching stays
//! (retain 0.52) and adaptive teaching adds an analogy (retain 0.78).

pub const SIM_SEED: u64 = 42;
pub const SIM_LEARNERS: usize = 200;

const P_FIRST_TRY: f64 = 0.40;
const P_RETAIN_IF_SUCCEEDED: f64 = 0.84;
const P_RETAIN_FIXED_IF_STRUGGLED: f64 = 0.52;
const P_RETAIN_ADAPTIVE_IF_STRUGGLED: f64 = 0.78;

#[derive(Clone, Debug, PartialEq)]
pub struct SimReport {
    pub seed: u64,
    pub learners: usize,
    pub adaptive_correct: usize,
    pub fixed_correct: usize,
    pub first_try_successes: usize,
    pub struggled: usize,
    pub adaptive_among_first_try: usize,
    pub fixed_among_first_try: usize,
    pub adaptive_among_struggled: usize,
    pub fixed_among_struggled: usize,
    pub assumption: String,
    pub limitation: String,
}

impl SimReport {
    pub fn adaptive_percent(&self) -> f64 {
        percent(self.adaptive_correct, self.learners)
    }

    pub fn fixed_percent(&self) -> f64 {
        percent(self.fixed_correct, self.learners)
    }
}

fn percent(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.0
    } else {
        (part as f64) * 100.0 / (whole as f64)
    }
}

fn next_unit(state: &mut u64) -> f64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1);
    ((*state >> 33) as f64) / ((1u64 << 31) as f64)
}

pub fn run(seed: u64, learners: usize) -> SimReport {
    let mut state = seed;
    let mut adaptive_correct = 0;
    let mut fixed_correct = 0;
    let mut first_try_successes = 0;
    let mut adaptive_among_first_try = 0;
    let mut fixed_among_first_try = 0;
    let mut adaptive_among_struggled = 0;
    let mut fixed_among_struggled = 0;

    for _ in 0..learners {
        let succeeded = next_unit(&mut state) < P_FIRST_TRY;
        let draw_fixed = next_unit(&mut state);
        let draw_adaptive = next_unit(&mut state);
        if succeeded {
            first_try_successes += 1;
            if draw_fixed < P_RETAIN_IF_SUCCEEDED {
                fixed_correct += 1;
                fixed_among_first_try += 1;
            }
            if draw_adaptive < P_RETAIN_IF_SUCCEEDED {
                adaptive_correct += 1;
                adaptive_among_first_try += 1;
            }
        } else {
            if draw_fixed < P_RETAIN_FIXED_IF_STRUGGLED {
                fixed_correct += 1;
                fixed_among_struggled += 1;
            }
            if draw_adaptive < P_RETAIN_ADAPTIVE_IF_STRUGGLED {
                adaptive_correct += 1;
                adaptive_among_struggled += 1;
            }
        }
    }

    let struggled = learners - first_try_successes;
    SimReport {
        seed,
        learners,
        adaptive_correct,
        fixed_correct,
        first_try_successes,
        struggled,
        adaptive_among_first_try,
        fixed_among_first_try,
        adaptive_among_struggled,
        fixed_among_struggled,
        assumption: format!(
            "About {:.0}% succeed on the harder format. Both policies then retain with probability {P_RETAIN_IF_SUCCEEDED:.2}, so a switch is not required. The rest miss it. Fixed teaching stays (retain {P_RETAIN_FIXED_IF_STRUGGLED:.2}). Adaptive teaching adds an analogy (retain {P_RETAIN_ADAPTIVE_IF_STRUGGLED:.2}).",
            P_FIRST_TRY * 100.0
        ),
        limitation: "Synthetic learners, seed 42, not a human study. The rule is a baseline; a model waits on real labels.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_gap_does_not_drift() {
        let report = run(SIM_SEED, SIM_LEARNERS);
        assert_eq!(report.adaptive_correct, 161);
        assert_eq!(report.fixed_correct, 120);
        assert_eq!(report.first_try_successes, 72);
        assert_eq!(report.struggled, 128);
        assert_eq!(report.adaptive_among_struggled, 102);
        assert_eq!(report.fixed_among_struggled, 60);
        assert_eq!(report.adaptive_among_first_try, 59);
        assert_eq!(report.fixed_among_first_try, 60);
        assert!(report.adaptive_correct > report.fixed_correct);
        assert!((report.adaptive_percent() - 80.5).abs() < 0.05);
        assert!((report.fixed_percent() - 60.0).abs() < 0.05);
        let again = run(SIM_SEED, SIM_LEARNERS);
        assert_eq!(report, again);
    }
}
