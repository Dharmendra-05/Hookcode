//! Deterministic format rules. This is a baseline, not a trained model.

pub const POLICY_VERSION: &str = "rules-v1";
pub const DIFFICULTY_POLICY_VERSION: &str = "difficulty-v1";
pub const IDLE_SWITCH_MS: u64 = 8_000;
pub const ERRORS_TO_SWITCH: u32 = 2;
pub const CORRECT_TO_LEVEL_UP: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DifficultyState {
    pub level: usize,
    pub correct_streak: u32,
    pub wrong_streak: u32,
}

pub fn update_difficulty(mut state: DifficultyState, correct: bool) -> DifficultyState {
    if correct {
        state.correct_streak = state.correct_streak.saturating_add(1);
        state.wrong_streak = 0;
        if state.correct_streak >= CORRECT_TO_LEVEL_UP {
            state.level = (state.level + 1).min(2);
            state.correct_streak = 0;
        }
    } else {
        state.correct_streak = 0;
        state.wrong_streak = state.wrong_streak.saturating_add(1);
        if state.wrong_streak >= ERRORS_TO_SWITCH {
            state.level = state.level.saturating_sub(1);
            state.wrong_streak = 0;
        }
    }
    state
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Predict,
    Analogy,
    Retention,
    Done,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Predict => "predict",
            Self::Analogy => "analogy",
            Self::Retention => "retention",
            Self::Done => "done",
        }
    }

    pub fn format_name(self) -> &'static str {
        match self {
            Self::Predict => "predict_output",
            Self::Analogy => "analogy",
            Self::Retention => "retention",
            Self::Done => "done",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "predict" => Ok(Self::Predict),
            "analogy" => Ok(Self::Analogy),
            "retention" => Ok(Self::Retention),
            "done" => Ok(Self::Done),
            other => Err(format!("unknown phase {other}")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub error_streak: u32,
    pub switched: bool,
}

impl Progress {
    pub fn new_concept() -> Self {
        Self {
            phase: Phase::Predict,
            error_streak: 0,
            switched: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Signal {
    Correct,
    Wrong,
    Idle { ms: u64 },
    Lost,
    StuckReplay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub progress: Progress,
    pub reason: String,
    pub changed_card: bool,
}

pub fn apply(progress: Progress, signal: Signal) -> Outcome {
    match (progress.phase, signal) {
        (Phase::Predict, Signal::Wrong) => {
            let streak = progress.error_streak.saturating_add(1);
            if streak >= ERRORS_TO_SWITCH {
                Outcome {
                    progress: Progress {
                        phase: Phase::Analogy,
                        error_streak: streak,
                        switched: true,
                    },
                    reason: format!("error_streak={streak} → analogy for this concept"),
                    changed_card: true,
                }
            } else {
                Outcome {
                    progress: Progress {
                        phase: Phase::Predict,
                        error_streak: streak,
                        switched: false,
                    },
                    reason: format!("error_streak={streak} → stay on predict_output"),
                    changed_card: false,
                }
            }
        }
        (Phase::Predict, Signal::Correct) => Outcome {
            progress: Progress {
                phase: Phase::Retention,
                error_streak: progress.error_streak,
                switched: progress.switched,
            },
            reason: "correct on predict_output → retention".to_string(),
            changed_card: true,
        },
        (Phase::Predict, Signal::Idle { ms }) if ms >= IDLE_SWITCH_MS => Outcome {
            progress: Progress {
                phase: Phase::Analogy,
                error_streak: progress.error_streak,
                switched: true,
            },
            reason: format!("idle_ms={IDLE_SWITCH_MS} → analogy for this concept"),
            changed_card: true,
        },
        (Phase::Predict, Signal::Lost) => Outcome {
            progress: Progress {
                phase: Phase::Analogy,
                error_streak: progress.error_streak,
                switched: true,
            },
            reason: "learner_lost → analogy for this concept".to_string(),
            changed_card: true,
        },
        (Phase::Predict, Signal::StuckReplay) => Outcome {
            progress: Progress {
                phase: Phase::Analogy,
                error_streak: ERRORS_TO_SWITCH,
                switched: true,
            },
            reason: format!("error_streak={ERRORS_TO_SWITCH} → analogy for this concept"),
            changed_card: true,
        },
        (Phase::Analogy, Signal::Correct | Signal::Wrong) => Outcome {
            progress: Progress {
                phase: Phase::Retention,
                error_streak: progress.error_streak,
                switched: true,
            },
            reason: "analogy complete → retention".to_string(),
            changed_card: true,
        },
        (Phase::Retention, Signal::Correct | Signal::Wrong) => Outcome {
            progress: Progress {
                phase: Phase::Done,
                error_streak: progress.error_streak,
                switched: progress.switched,
            },
            reason: "retention recorded → next concept".to_string(),
            changed_card: true,
        },
        _ => Outcome {
            progress,
            reason: "no format change".to_string(),
            changed_card: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> Progress {
        Progress::new_concept()
    }

    #[test]
    fn one_wrong_stays_on_predict() {
        let outcome = apply(fresh(), Signal::Wrong);
        assert!(!outcome.changed_card);
        assert_eq!(outcome.progress.phase, Phase::Predict);
        assert_eq!(outcome.progress.error_streak, 1);
        assert!(!outcome.progress.switched);
        assert_eq!(outcome.reason, "error_streak=1 → stay on predict_output");
    }

    #[test]
    fn two_wrongs_switch_to_analogy() {
        let once = apply(fresh(), Signal::Wrong);
        let twice = apply(once.progress, Signal::Wrong);
        assert!(twice.changed_card);
        assert_eq!(twice.progress.phase, Phase::Analogy);
        assert!(twice.progress.switched);
        assert_eq!(twice.reason, "error_streak=2 → analogy for this concept");
    }

    #[test]
    fn one_correct_goes_to_retention_without_switching() {
        let outcome = apply(fresh(), Signal::Correct);
        assert!(outcome.changed_card);
        assert_eq!(outcome.progress.phase, Phase::Retention);
        assert!(!outcome.progress.switched);
        assert_eq!(outcome.reason, "correct on predict_output → retention");
    }

    #[test]
    fn idle_below_threshold_does_not_switch() {
        let outcome = apply(fresh(), Signal::Idle { ms: IDLE_SWITCH_MS - 1 });
        assert!(!outcome.changed_card);
        assert_eq!(outcome.progress.phase, Phase::Predict);
        assert_eq!(outcome.reason, "no format change");
    }

    #[test]
    fn idle_at_threshold_switches() {
        let outcome = apply(fresh(), Signal::Idle { ms: IDLE_SWITCH_MS });
        assert_eq!(outcome.progress.phase, Phase::Analogy);
        assert_eq!(
            outcome.reason,
            "idle_ms=8000 → analogy for this concept"
        );
    }

    #[test]
    fn lost_and_stuck_replay_switch_once() {
        let lost = apply(fresh(), Signal::Lost);
        assert_eq!(lost.reason, "learner_lost → analogy for this concept");
        let stuck = apply(fresh(), Signal::StuckReplay);
        assert_eq!(stuck.reason, "error_streak=2 → analogy for this concept");
        let again = apply(stuck.progress, Signal::Lost);
        assert!(!again.changed_card);
        assert_eq!(again.progress.phase, Phase::Analogy);
    }

    #[test]
    fn analogy_and_retention_advance_and_do_not_flip_back() {
        let switched = apply(fresh(), Signal::StuckReplay).progress;
        let after_analogy = apply(switched, Signal::Wrong);
        assert_eq!(after_analogy.progress.phase, Phase::Retention);
        let idle = apply(after_analogy.progress.clone(), Signal::Idle { ms: 20_000 });
        assert_eq!(idle.progress.phase, Phase::Retention);
        let done = apply(after_analogy.progress, Signal::Correct);
        assert_eq!(done.progress.phase, Phase::Done);
        assert_eq!(done.reason, "retention recorded → next concept");
    }
}
