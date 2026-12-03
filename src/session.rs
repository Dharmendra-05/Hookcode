use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};

use crate::ai::GeneratedQuestion;
use crate::cards::{Catalog, Piece};
use crate::curriculum::{self, Curriculum, Question as CurriculumQuestion};
use crate::policy::{self, Phase, Progress, Signal, POLICY_VERSION};
use crate::simulator::{self, SimReport, SIM_LEARNERS, SIM_SEED};

#[derive(Debug)]
pub struct AppError(pub String);

impl std::fmt::Display for AppError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(value: rusqlite::Error) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for AppError {
    fn from(value: String) -> Self {
        Self(value)
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct CardView {
    pub id: String,
    pub concept_id: String,
    pub concept_title: String,
    pub concept_index: usize,
    pub concept_count: usize,
    pub format: String,
    pub objective: String,
    pub prompt: String,
    pub code: Vec<String>,
    pub analogy: Option<String>,
    pub options: Vec<String>,
    pub reason: String,
    pub policy_version: String,
    pub error_streak: u32,
    pub switched: bool,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Feedback {
    pub correct: Option<bool>,
    pub explanation: Option<String>,
    pub message: String,
    pub reason: String,
    pub switched: bool,
    pub option_index: Option<usize>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct MasteryRow {
    pub concept_id: String,
    pub title: String,
    pub status: String,
    pub retention_correct: Option<bool>,
    pub practice_correct: u32,
    pub practice_attempts: u32,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct DecisionRow {
    pub concept_id: String,
    pub selected_format: String,
    pub reason: String,
    pub policy_version: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Dashboard {
    pub mastery: Vec<MasteryRow>,
    pub decisions: Vec<DecisionRow>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct SessionView {
    pub learner_id: String,
    pub all_done: bool,
    pub card: Option<CardView>,
    pub feedback: Option<Feedback>,
    pub dashboard: Dashboard,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct LessonSummary {
    pub id: String,
    pub title: String,
    pub objective: String,
    pub prerequisites: Vec<String>,
    pub attempted: u32,
    pub correct: u32,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct PracticeQuestionView {
    pub id: String,
    pub concept_id: String,
    pub concept_title: String,
    pub objective: String,
    pub difficulty: String,
    pub format: String,
    pub format_label: String,
    pub prompt: String,
    pub code: Vec<String>,
    pub analogy: Option<String>,
    pub options: Vec<String>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct PracticeView {
    pub learner_id: String,
    pub policy_version: String,
    pub selected_concept: String,
    pub difficulty: String,
    pub streak: u32,
    pub xp: u32,
    pub attempts: u32,
    pub correct: u32,
    pub accuracy: u32,
    pub questions_served: u32,
    pub current: Option<PracticeQuestionView>,
    pub lessons: Vec<LessonSummary>,
    pub history: Vec<PracticeHistoryRow>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct PracticeHistoryRow {
    pub attempt_id: String,
    pub card_id: String,
    pub concept_id: String,
    pub concept_title: String,
    pub difficulty: String,
    pub format: String,
    pub correct: bool,
    pub duration_ms: u32,
    pub created_at: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct PracticeFeedback {
    pub correct: bool,
    pub correct_answer: String,
    pub explanation: String,
    pub insight: String,
    pub correction: String,
    pub xp_earned: u32,
    pub streak: u32,
    pub difficulty: String,
    pub attempts: u32,
    pub correct_total: u32,
    pub attempt: PracticeHistoryRow,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct LessonDetail {
    pub id: String,
    pub title: String,
    pub objective: String,
    pub prerequisites: Vec<String>,
    pub example_code: Vec<String>,
    pub example_output: String,
    pub explanation: String,
    pub insight: String,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct ImportedAttempt {
    pub attempt_id: String,
    pub card_id: String,
    pub concept_id: String,
    pub difficulty: String,
    pub format: String,
    pub correct: bool,
    pub duration_ms: u32,
    pub created_at: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct GeneratedVariantView {
    pub id: String,
    pub concept_id: String,
    pub concept_title: String,
    pub format: String,
    pub prompt: String,
    pub code: Vec<String>,
    pub analogy: String,
    pub options: Vec<String>,
    pub generated_by: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct GeneratedCardView {
    pub id: String,
    pub concept_id: String,
    pub concept_title: String,
    pub format: String,
    pub objective: String,
    pub prompt: String,
    pub code: Vec<String>,
    pub analogy: String,
    pub options: Vec<String>,
    pub generated_by: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct GeneratedFeedback {
    pub correct: bool,
    pub explanation: String,
    pub message: String,
}

pub struct App {
    db: Connection,
    catalog: Catalog,
    curriculum: Curriculum,
}

impl App {
    pub fn open(path: &str) -> Result<Self, AppError> {
        let db = Connection::open(path)?;
        Self::from_connection(db)
    }

    #[cfg(test)]
    pub fn open_memory() -> Result<Self, AppError> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(db: Connection) -> Result<Self, AppError> {
        migrate(&db)?;
        let catalog = Catalog::load()?;
        let curriculum = Curriculum::load()?;
        Ok(Self { db, catalog, curriculum })
    }

    pub fn start_practice(&mut self) -> Result<PracticeView, AppError> {
        let learner_id = new_id();
        let first = self
            .curriculum
            .concepts
            .first()
            .ok_or_else(|| AppError("curriculum has no lessons".into()))?;
        self.db.execute(
            "INSERT INTO practice_profile (learner_id, selected_concept, difficulty_index, streak, wrong_streak, xp, current_card_id, created_at)
             VALUES (?1, ?2, 0, 0, 0, 0, NULL, ?3)",
            params![learner_id, first.id, now_stamp()],
        )?;
        self.db.execute(
            "INSERT INTO practice_topic_state (learner_id, concept_id, difficulty_index, streak, wrong_streak) VALUES (?1, ?2, 0, 0, 0)",
            params![learner_id, first.id],
        )?;
        self.practice_view(&learner_id)
    }

    pub fn lesson_catalog(&self) -> Vec<LessonSummary> {
        self.curriculum
            .concepts
            .iter()
            .map(|concept| LessonSummary {
                id: concept.id.clone(),
                title: concept.title.clone(),
                objective: concept.objective.clone(),
                prerequisites: concept.prerequisites.clone(),
                attempted: 0,
                correct: 0,
            })
            .collect()
    }

    pub fn lesson_detail(&self, concept_id: &str) -> Result<LessonDetail, AppError> {
        let concept = self
            .curriculum
            .concept(concept_id)
            .ok_or_else(|| AppError(format!("lesson not found: {concept_id}")))?;
        let level = concept
            .levels
            .first()
            .ok_or_else(|| AppError(format!("lesson has no examples: {concept_id}")))?;
        Ok(LessonDetail {
            id: concept.id.clone(),
            title: concept.title.clone(),
            objective: concept.objective.clone(),
            prerequisites: concept.prerequisites.clone(),
            example_code: level.code.clone(),
            example_output: level.expected_output.clone(),
            explanation: level.explanation.clone(),
            insight: level.insight.clone(),
        })
    }

    pub fn resume_practice(&mut self, learner_id: &str) -> Result<PracticeView, AppError> {
        self.practice_view(learner_id)
    }

    pub fn select_practice_lesson(
        &mut self,
        learner_id: &str,
        concept_id: &str,
    ) -> Result<PracticeView, AppError> {
        if self.curriculum.concept(concept_id).is_none() {
            return Err(AppError(format!("lesson not found: {concept_id}")));
        }
        self.load_practice_profile(learner_id)?;
        self.db.execute(
            "INSERT OR IGNORE INTO practice_topic_state (learner_id, concept_id, difficulty_index, streak, wrong_streak) VALUES (?1, ?2, 0, 0, 0)",
            params![learner_id, concept_id],
        )?;
        self.db.execute(
            "UPDATE practice_profile SET selected_concept = ?1 WHERE learner_id = ?2",
            params![concept_id, learner_id],
        )?;
        self.practice_view(learner_id)
    }

    pub fn answer_practice(
        &mut self,
        learner_id: &str,
        card_id: &str,
        option_index: usize,
        duration_ms: u32,
    ) -> Result<PracticeFeedback, AppError> {
        let profile = self.load_practice_profile(learner_id)?;
        let current_card: String = self.db.query_row(
            "SELECT current_card_id FROM practice_current WHERE learner_id = ?1 AND concept_id = ?2",
            params![learner_id, profile.selected_concept],
            |row| row.get(0),
        ).map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => AppError("there is no active question for this lesson".into()),
            other => AppError(other.to_string()),
        })?;
        if current_card != card_id {
            return Err(AppError("question mismatch or already answered".into()));
        }
        let (concept_id, difficulty, format) = parse_question_id(card_id)?;
        let question = self.curriculum.question(
            &concept_id,
            &difficulty,
            &format,
            learner_id,
        )?;
        if option_index >= question.options.len() {
            return Err(AppError("answer choice is out of range".into()));
        }
        let correct = option_index == question.answer_index;
        let earned = if correct { 10 } else { 3 };
        let now = now_stamp();
        let attempt_id = new_id();
        let duration_ms = duration_ms.min(600_000);
        self.db.execute(
            "INSERT INTO practice_attempt (attempt_id, learner_id, card_id, concept_id, difficulty, format, option_index, correct, duration_ms, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![attempt_id, learner_id, card_id, concept_id, difficulty, format, option_index as i64, correct as i64, duration_ms as i64, now],
        )?;
        self.db.execute(
            "DELETE FROM practice_current WHERE learner_id = ?1 AND concept_id = ?2 AND current_card_id = ?3",
            params![learner_id, concept_id, card_id],
        )?;

        let updated = policy::update_difficulty(
            policy::DifficultyState {
                level: profile.difficulty_index,
                correct_streak: profile.streak,
                wrong_streak: profile.wrong_streak,
            },
            correct,
        );
        let difficulty_index = updated.level;
        let streak_for_store = updated.correct_streak;
        let wrong_streak = updated.wrong_streak;
        self.db.execute(
            "UPDATE practice_topic_state SET difficulty_index = ?1, streak = ?2, wrong_streak = ?3 WHERE learner_id = ?4 AND concept_id = ?5",
            params![difficulty_index as i64, streak_for_store as i64, wrong_streak as i64, learner_id, concept_id],
        )?;
        self.db.execute(
            "UPDATE practice_profile SET xp = xp + ?1, current_card_id = NULL WHERE learner_id = ?2",
            params![earned as i64, learner_id],
        )?;
        let (attempts, correct_total): (i64, i64) = self.db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(correct), 0) FROM practice_attempt WHERE learner_id = ?1",
            params![learner_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let correction = if correct {
            String::new()
        } else {
            question.wrong_feedback.clone()
        };
        Ok(PracticeFeedback {
            correct,
            correct_answer: question.options[question.answer_index].clone(),
            explanation: question.explanation,
            insight: question.insight,
            correction,
            xp_earned: earned,
            streak: streak_for_store,
            difficulty: curriculum::DIFFICULTIES[difficulty_index].to_string(),
            attempts: attempts as u32,
            correct_total: correct_total as u32,
            attempt: PracticeHistoryRow {
                attempt_id,
                card_id: card_id.to_string(),
                concept_id: concept_id.clone(),
                concept_title: self.curriculum.concept(&concept_id).map(|item| item.title.clone()).unwrap_or(concept_id),
                difficulty,
                format,
                correct,
                duration_ms,
                created_at: now,
            },
        })
    }

    pub fn generated_variant_context(
        &self,
        learner_id: &str,
        format: &str,
    ) -> Result<(String, String, String), AppError> {
        if !curriculum::FORMATS.contains(&format) {
            return Err(AppError(format!("unknown question format: {format}")));
        }
        let profile = self.load_practice_profile(learner_id)?;
        let concept = self
            .curriculum
            .concept(&profile.selected_concept)
            .ok_or_else(|| AppError("selected lesson was not found".into()))?;
        Ok((concept.id.clone(), concept.title.clone(), concept.objective.clone()))
    }

    pub fn store_practice_variant(
        &self,
        learner_id: &str,
        concept_id: &str,
        format: &str,
        question: &GeneratedQuestion,
    ) -> Result<GeneratedVariantView, AppError> {
        question.validate()?;
        self.load_practice_profile(learner_id)?;
        let concept = self
            .curriculum
            .concept(concept_id)
            .ok_or_else(|| AppError(format!("lesson not found: {concept_id}")))?;
        let config = crate::settings::load().map_err(AppError)?;
        let id = format!("variant-{}", new_id());
        self.db.execute(
            "INSERT INTO practice_variant (variant_id, learner_id, concept_id, format, question_json, model, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, learner_id, concept_id, format, serde_json::to_string(question).map_err(|error| AppError(error.to_string()))?, config.model, now_stamp()],
        )?;
        Ok(GeneratedVariantView {
            id,
            concept_id: concept.id.clone(),
            concept_title: concept.title.clone(),
            format: format.to_string(),
            prompt: question.question.clone(),
            code: question.code.clone(),
            analogy: question.analogy.clone(),
            options: question.options.clone(),
            generated_by: config.model,
        })
    }

    pub fn answer_practice_variant(
        &mut self,
        learner_id: &str,
        variant_id: &str,
        option_index: usize,
        duration_ms: u32,
    ) -> Result<PracticeFeedback, AppError> {
        let profile = self.load_practice_profile(learner_id)?;
        let row = self.db.query_row(
            "SELECT concept_id, format, question_json, model FROM practice_variant WHERE variant_id = ?1 AND learner_id = ?2",
            params![variant_id, learner_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, String>(3)?)),
        );
        let (concept_id, _format, question_json, _model) = match row {
            Ok(row) => row,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Err(AppError("AI question was not found".into())),
            Err(error) => return Err(error.into()),
        };
        let already_answered: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM practice_attempt WHERE learner_id = ?1 AND card_id = ?2)",
            params![learner_id, variant_id],
            |row| row.get(0),
        )?;
        if already_answered {
            return Err(AppError("this AI question has already been answered".into()));
        }
        let question: GeneratedQuestion = serde_json::from_str(&question_json)
            .map_err(|error| AppError(format!("stored AI question is invalid: {error}")))?;
        if option_index >= question.options.len() {
            return Err(AppError("answer choice is out of range".into()));
        }
        let correct = option_index == question.answer_index;
        let earned = if correct { 10 } else { 3 };
        let duration_ms = duration_ms.min(600_000);
        let attempt_id = new_id();
        let now = now_stamp();
        self.db.execute(
            "INSERT INTO practice_attempt (attempt_id, learner_id, card_id, concept_id, difficulty, format, option_index, correct, duration_ms, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'ai_remix', ?6, ?7, ?8, ?9)",
            params![attempt_id, learner_id, variant_id, concept_id, curriculum::DIFFICULTIES[profile.difficulty_index], option_index as i64, correct as i64, duration_ms as i64, now],
        )?;
        let updated = policy::update_difficulty(
            policy::DifficultyState {
                level: profile.difficulty_index,
                correct_streak: profile.streak,
                wrong_streak: profile.wrong_streak,
            },
            correct,
        );
        let difficulty_index = updated.level;
        let streak = updated.correct_streak;
        let wrong_streak = updated.wrong_streak;
        self.db.execute(
            "UPDATE practice_topic_state SET difficulty_index = ?1, streak = ?2, wrong_streak = ?3 WHERE learner_id = ?4 AND concept_id = ?5",
            params![difficulty_index as i64, streak as i64, wrong_streak as i64, learner_id, concept_id],
        )?;
        self.db.execute(
            "UPDATE practice_profile SET xp = xp + ?1 WHERE learner_id = ?2",
            params![earned as i64, learner_id],
        )?;
        let (attempts, correct_total): (i64, i64) = self.db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(correct), 0) FROM practice_attempt WHERE learner_id = ?1",
            params![learner_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok(PracticeFeedback {
            correct,
            correct_answer: question.options[question.answer_index].clone(),
            explanation: question.explanation,
            insight: "This question was generated by your selected AI model. Compare its reasoning with the lesson.".into(),
            correction: if correct { String::new() } else { "Re-read the explanation and trace the code one step at a time.".into() },
            xp_earned: earned,
            streak,
            difficulty: curriculum::DIFFICULTIES[difficulty_index].into(),
            attempts: attempts as u32,
            correct_total: correct_total as u32,
            attempt: PracticeHistoryRow {
                attempt_id,
                card_id: variant_id.to_string(),
                concept_id: concept_id.clone(),
                concept_title: self.curriculum.concept(&concept_id).map(|item| item.title.clone()).unwrap_or(concept_id),
                difficulty: curriculum::DIFFICULTIES[profile.difficulty_index].to_string(),
                format: "ai_remix".into(),
                correct,
                duration_ms,
                created_at: now,
            },
        })
    }

    pub fn import_practice_history(
        &mut self,
        learner_id: &str,
        attempts: &[ImportedAttempt],
    ) -> Result<PracticeView, AppError> {
        self.load_practice_profile(learner_id)?;
        let transaction = self.db.transaction()?;
        for attempt in attempts {
            if self.curriculum.concept(&attempt.concept_id).is_none()
                || !curriculum::DIFFICULTIES.contains(&attempt.difficulty.as_str())
                || !(curriculum::FORMATS.contains(&attempt.format.as_str()) || attempt.format == "ai_remix")
                || attempt.attempt_id.len() > 100
                || attempt.card_id.len() > 160
            {
                return Err(AppError("cloud history contains an unsupported attempt".into()));
            }
            let inserted = transaction.execute(
                "INSERT OR IGNORE INTO practice_attempt (attempt_id, learner_id, card_id, concept_id, difficulty, format, option_index, correct, duration_ms, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?9)",
                params![attempt.attempt_id, learner_id, attempt.card_id, attempt.concept_id, attempt.difficulty, attempt.format, attempt.correct as i64, attempt.duration_ms.min(600_000) as i64, attempt.created_at],
            )?;
            if inserted > 0 {
                transaction.execute(
                    "INSERT OR IGNORE INTO practice_served (learner_id, card_id, created_at) VALUES (?1, ?2, ?3)",
                    params![learner_id, attempt.card_id, attempt.created_at],
                )?;
                transaction.execute(
                    "UPDATE practice_profile SET xp = xp + ?1 WHERE learner_id = ?2",
                    params![if attempt.correct { 10 } else { 3 }, learner_id],
                )?;
            }
        }
        transaction.execute(
            "UPDATE practice_profile SET current_card_id = NULL WHERE learner_id = ?1 AND current_card_id IN (SELECT card_id FROM practice_attempt WHERE learner_id = ?1)",
            params![learner_id],
        )?;
        transaction.execute(
            "DELETE FROM practice_current WHERE learner_id = ?1 AND current_card_id IN (SELECT card_id FROM practice_attempt WHERE learner_id = ?1)",
            params![learner_id],
        )?;
        transaction.commit()?;
        self.practice_view(learner_id)
    }

    pub fn start_demo(&mut self) -> Result<SessionView, AppError> {
        self.start_session()
    }

    pub fn start_session(&mut self) -> Result<SessionView, AppError> {
        let learner_id = new_id();
        let now = now_stamp();
        self.db.execute(
            "INSERT INTO learner (learner_id, created_at) VALUES (?1, ?2)",
            params![learner_id, now],
        )?;
        self.db.execute(
            "INSERT INTO learner_state (learner_id, concept_index, phase, error_streak, switched)
             VALUES (?1, 0, 'predict', 0, 0)",
            params![learner_id],
        )?;
        self.log(
            &learner_id,
            0,
            "predict_output",
            "concept start → predict_output",
        )?;
        self.view(&learner_id, None)
    }

    pub fn resume_session(&self, learner_id: &str) -> Result<SessionView, AppError> {
        self.view(learner_id, None)
    }

    pub fn generation_context(
        &self,
        learner_id: &str,
    ) -> Result<(String, String, String, String), AppError> {
        let stored = self.load_state(learner_id)?;
        if stored.phase == Phase::Done {
            return Err(AppError("finish the learning path before generating practice".into()));
        }
        let concept = self.catalog.concept(stored.concept_index)?;
        Ok((
            concept.id.clone(),
            concept.title.clone(),
            concept.objective.clone(),
            stored.phase.format_name().to_string(),
        ))
    }

    pub fn store_generated_question(
        &self,
        learner_id: &str,
        concept_id: &str,
        generated_format: &str,
        question: &GeneratedQuestion,
    ) -> Result<GeneratedCardView, AppError> {
        question.validate()?;
        let stored = self.load_state(learner_id)?;
        let concept = self.catalog.concept(stored.concept_index)?;
        if concept.id != concept_id || stored.phase.format_name() != generated_format {
            return Err(AppError("learner lesson changed while the question was generated".into()));
        }
        let id = new_id();
        let model = std::env::var("HOOKCODE_OPENROUTER_MODEL")
            .unwrap_or_else(|_| crate::ai::DEFAULT_MODEL.to_string());
        self.db.execute(
            "INSERT INTO generated_question (card_id, learner_id, concept_id, format, question_json, model, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                learner_id,
                concept_id,
                generated_format,
                serde_json::to_string(question).map_err(|error| AppError(error.to_string()))?,
                model,
                now_stamp(),
            ],
        )?;
        Ok(GeneratedCardView {
            id,
            concept_id: concept.id.clone(),
            concept_title: concept.title.clone(),
            format: generated_format.to_string(),
            objective: concept.objective.clone(),
            prompt: question.question.clone(),
            code: question.code.clone(),
            analogy: question.analogy.clone(),
            options: question.options.clone(),
            generated_by: model,
        })
    }

    pub fn answer_generated(
        &self,
        learner_id: &str,
        card_id: &str,
        option_index: usize,
    ) -> Result<GeneratedFeedback, AppError> {
        let row = self.db.query_row(
            "SELECT concept_id, question_json FROM generated_question WHERE card_id = ?1 AND learner_id = ?2",
            params![card_id, learner_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        );
        let (concept_id, question_json) = match row {
            Ok(row) => row,
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                return Err(AppError("generated question not found for this learner".into()));
            }
            Err(error) => return Err(error.into()),
        };
        let question: GeneratedQuestion = serde_json::from_str(&question_json)
            .map_err(|error| AppError(format!("stored question is invalid: {error}")))?;
        if option_index >= question.options.len() {
            return Err(AppError("option is out of range".into()));
        }
        let already_answered: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM attempt WHERE learner_id = ?1 AND card_id = ?2 AND format = 'ai_generated')",
            params![learner_id, card_id],
            |row| row.get(0),
        )?;
        if already_answered {
            return Err(AppError("this generated question has already been answered".into()));
        }
        let correct = option_index == question.answer_index;
        self.db.execute(
            "INSERT INTO attempt (learner_id, concept_id, card_id, format, correct, option_index, created_at)
             VALUES (?1, ?2, ?3, 'ai_generated', ?4, ?5, ?6)",
            params![learner_id, concept_id, card_id, correct as i64, option_index as i64, now_stamp()],
        )?;
        Ok(GeneratedFeedback {
            correct,
            explanation: question.explanation,
            message: if correct {
                "Correct. This AI-generated attempt was saved to your progress.".into()
            } else {
                "Not quite. Review the explanation, then try another generated question.".into()
            },
        })
    }

    pub fn answer(
        &mut self,
        learner_id: &str,
        card_id: &str,
        option_index: usize,
    ) -> Result<SessionView, AppError> {
        let stored = self.load_state(learner_id)?;
        if stored.phase == Phase::Done {
            return Err(AppError("this demo path is already finished".into()));
        }
        let concept = self.catalog.concept(stored.concept_index)?;
        let piece = self.catalog.piece(stored.concept_index, stored.phase)?;
        if piece.id != card_id {
            return Err(AppError(format!(
                "card mismatch: expected {}, got {card_id}",
                piece.id
            )));
        }
        if option_index >= piece.options.len() {
            return Err(AppError("option is out of range".into()));
        }
        let correct = option_index == piece.answer_index;
        self.db.execute(
            "INSERT INTO attempt (learner_id, concept_id, card_id, format, correct, option_index, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                learner_id,
                concept.id,
                piece.id,
                stored.phase.format_name(),
                correct as i64,
                option_index as i64,
                now_stamp(),
            ],
        )?;
        let signal = if correct { Signal::Correct } else { Signal::Wrong };
        let mut outcome = policy::apply(stored.progress(), signal);
        if outcome.progress.phase == Phase::Done
            && stored.concept_index + 1 >= self.catalog.concepts.len()
        {
            outcome.reason = "retention recorded → path complete".to_string();
        }
        let reveal = outcome.changed_card;
        let feedback = Feedback {
            correct: Some(correct),
            explanation: if reveal {
                Some(piece.explanation.clone())
            } else {
                None
            },
            message: if !correct && !outcome.changed_card {
                "Not quite. The format stays until a second miss.".to_string()
            } else if correct {
                "Correct.".to_string()
            } else if outcome.progress.phase == Phase::Analogy {
                "Second miss. Switching to an analogy for this concept.".to_string()
            } else {
                "Recorded.".to_string()
            },
            reason: outcome.reason.clone(),
            switched: outcome.progress.switched && outcome.changed_card && stored.phase == Phase::Predict,
            option_index: Some(option_index),
        };
        self.commit_outcome(learner_id, stored.concept_index, &outcome)?;
        self.view(learner_id, Some(feedback))
    }

    pub fn signal(&mut self, learner_id: &str, kind: &str) -> Result<SessionView, AppError> {
        let stored = self.load_state(learner_id)?;
        let signal = match kind {
            "idle" => Signal::Idle {
                ms: policy::IDLE_SWITCH_MS,
            },
            "lost" => Signal::Lost,
            "stuck" => Signal::StuckReplay,
            other => return Err(AppError(format!("unknown signal {other}"))),
        };
        let outcome = policy::apply(stored.progress(), signal);
        if !outcome.changed_card {
            return self.view(learner_id, None);
        }
        let previous = self.catalog.piece(stored.concept_index, stored.phase)?;
        let feedback = Feedback {
            correct: None,
            explanation: Some(previous.explanation.clone()),
            message: match kind {
                "stuck" => "Replaying a stuck attempt. The format switches now.".to_string(),
                "idle" => "No input for 8 seconds. Switching format.".to_string(),
                _ => "You asked for another way in. Switching format.".to_string(),
            },
            reason: outcome.reason.clone(),
            switched: true,
            option_index: None,
        };
        self.commit_outcome(learner_id, stored.concept_index, &outcome)?;
        self.view(learner_id, Some(feedback))
    }

    pub fn dashboard(&self, learner_id: &str) -> Result<Dashboard, AppError> {
        let _ = self.load_state(learner_id)?;
        self.dashboard_for(learner_id)
    }

    pub fn simulate(&self) -> SimReport {
        simulator::run(SIM_SEED, SIM_LEARNERS)
    }

    fn commit_outcome(
        &mut self,
        learner_id: &str,
        concept_index: usize,
        outcome: &policy::Outcome,
    ) -> Result<(), AppError> {
        let logged_format = if outcome.progress.phase == Phase::Done {
            "retention"
        } else {
            outcome.progress.phase.format_name()
        };
        self.log(learner_id, concept_index, logged_format, &outcome.reason)?;
        if outcome.progress.phase == Phase::Done && concept_index + 1 < self.catalog.concepts.len()
        {
            let next = concept_index + 1;
            self.save_state(learner_id, next, &Progress::new_concept())?;
            self.log(
                learner_id,
                next,
                "predict_output",
                "concept start → predict_output",
            )?;
            return Ok(());
        }
        self.save_state(learner_id, concept_index, &outcome.progress)?;
        Ok(())
    }

    fn practice_view(&mut self, learner_id: &str) -> Result<PracticeView, AppError> {
        let mut profile = self.load_practice_profile(learner_id)?;
        let current_card_id = match self.db.query_row(
            "SELECT current_card_id FROM practice_current WHERE learner_id = ?1 AND concept_id = ?2",
            params![learner_id, profile.selected_concept],
            |row| row.get::<_, String>(0),
        ) {
            Ok(card_id) => Some(card_id),
            Err(rusqlite::Error::QueryReturnedNoRows) => self.select_next_question(learner_id, &mut profile)?,
            Err(error) => return Err(error.into()),
        };
        let current = current_card_id
            .as_deref()
            .map(|card_id| self.practice_question_view(learner_id, card_id))
            .transpose()?;
        let (attempts, correct): (i64, i64) = self.db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(correct), 0) FROM practice_attempt WHERE learner_id = ?1",
            params![learner_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let served: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM practice_served WHERE learner_id = ?1",
            params![learner_id],
            |row| row.get(0),
        )?;
        let lessons = self
            .curriculum
            .concepts
            .iter()
            .map(|concept| {
                let (attempted, lesson_correct): (i64, i64) = self.db.query_row(
                    "SELECT COUNT(*), COALESCE(SUM(correct), 0) FROM practice_attempt WHERE learner_id = ?1 AND concept_id = ?2",
                    params![learner_id, concept.id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                Ok(LessonSummary {
                    id: concept.id.clone(),
                    title: concept.title.clone(),
                    objective: concept.objective.clone(),
                    prerequisites: concept.prerequisites.clone(),
                    attempted: attempted as u32,
                    correct: lesson_correct as u32,
                })
            })
            .collect::<Result<Vec<_>, AppError>>()?;
        let history = self.practice_history(learner_id)?;
        Ok(PracticeView {
            learner_id: learner_id.to_string(),
            policy_version: policy::DIFFICULTY_POLICY_VERSION.to_string(),
            selected_concept: profile.selected_concept,
            difficulty: curriculum::DIFFICULTIES[profile.difficulty_index.min(2)].to_string(),
            streak: profile.streak,
            xp: profile.xp,
            attempts: attempts as u32,
            correct: correct as u32,
            accuracy: if attempts == 0 { 0 } else { (correct * 100 / attempts) as u32 },
            questions_served: served as u32,
            current,
            lessons,
            history,
        })
    }

    fn select_next_question(
        &self,
        learner_id: &str,
        profile: &mut StoredPracticeProfile,
    ) -> Result<Option<String>, AppError> {
        let mut search_order = (profile.difficulty_index..curriculum::DIFFICULTIES.len()).collect::<Vec<_>>();
        search_order.extend(0..profile.difficulty_index);
        for difficulty_index in search_order {
            let difficulty = curriculum::DIFFICULTIES[difficulty_index];
            let mut candidates = Vec::new();
            for format in curriculum::FORMATS {
                let card_id = format!("{}-{difficulty}-{format}", profile.selected_concept);
                let served: bool = self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM practice_served WHERE learner_id = ?1 AND card_id = ?2)",
                    params![learner_id, card_id],
                    |row| row.get(0),
                )?;
                if !served {
                    candidates.push(card_id);
                }
            }
            if !candidates.is_empty() {
                profile.difficulty_index = difficulty_index;
                let entropy = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|duration| duration.as_nanos() as usize)
                    .unwrap_or(0);
                let slot = (stable_hash(learner_id) ^ entropy) % candidates.len();
                let card_id = candidates.swap_remove(slot);
                self.db.execute(
                    "INSERT INTO practice_served (learner_id, card_id, created_at) VALUES (?1, ?2, ?3)",
                    params![learner_id, card_id, now_stamp()],
                )?;
                self.db.execute(
                    "INSERT OR REPLACE INTO practice_current (learner_id, concept_id, current_card_id) VALUES (?1, ?2, ?3)",
                    params![learner_id, profile.selected_concept, card_id],
                )?;
                self.db.execute(
                    "UPDATE practice_topic_state SET difficulty_index = ?1 WHERE learner_id = ?2 AND concept_id = ?3",
                    params![difficulty_index as i64, learner_id, profile.selected_concept],
                )?;
                self.db.execute(
                    "UPDATE practice_profile SET current_card_id = ?1 WHERE learner_id = ?2",
                    params![card_id, learner_id],
                )?;
                profile.current_card_id = Some(card_id.clone());
                return Ok(Some(card_id));
            }
        }
        self.db.execute(
            "UPDATE practice_profile SET current_card_id = NULL WHERE learner_id = ?1",
            params![learner_id],
        )?;
        Ok(None)
    }

    fn practice_question_view(
        &self,
        learner_id: &str,
        card_id: &str,
    ) -> Result<PracticeQuestionView, AppError> {
        let (concept_id, difficulty, format) = parse_question_id(card_id)?;
        let question = self
            .curriculum
            .question(&concept_id, &difficulty, &format, learner_id)?;
        Ok(question_view(question))
    }

    fn practice_history(&self, learner_id: &str) -> Result<Vec<PracticeHistoryRow>, AppError> {
        let mut statement = self.db.prepare(
            "SELECT attempt_id, card_id, concept_id, difficulty, format, correct, duration_ms, created_at
             FROM practice_attempt WHERE learner_id = ?1 ORDER BY rowid DESC",
        )?;
        let rows = statement.query_map(params![learner_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)? != 0,
                row.get::<_, i64>(6)? as u32,
                row.get::<_, String>(7)?,
            ))
        })?;
        let mut history = Vec::new();
        for row in rows {
            let (attempt_id, card_id, concept_id, difficulty, format, correct, duration_ms, created_at) = row?;
            let title = self
                .curriculum
                .concept(&concept_id)
                .map(|concept| concept.title.clone())
                .unwrap_or_else(|| concept_id.clone());
            history.push(PracticeHistoryRow {
                attempt_id,
                card_id,
                concept_id,
                concept_title: title,
                difficulty,
                format,
                correct,
                duration_ms,
                created_at,
            });
        }
        Ok(history)
    }

    fn load_practice_profile(&self, learner_id: &str) -> Result<StoredPracticeProfile, AppError> {
        let row = self.db.query_row(
            "SELECT selected_concept, difficulty_index, streak, wrong_streak, xp, current_card_id FROM practice_profile WHERE learner_id = ?1",
            params![learner_id],
            |row| Ok(StoredPracticeProfile {
                selected_concept: row.get(0)?,
                difficulty_index: row.get::<_, i64>(1)?.clamp(0, 2) as usize,
                streak: row.get::<_, i64>(2)?.max(0) as u32,
                wrong_streak: row.get::<_, i64>(3)?.max(0) as u32,
                xp: row.get::<_, i64>(4)?.max(0) as u32,
                current_card_id: row.get(5)?,
            }),
        );
        match row {
            Ok(mut profile) => {
                if let Ok((level, streak, wrong_streak)) = self.db.query_row(
                    "SELECT difficulty_index, streak, wrong_streak FROM practice_topic_state WHERE learner_id = ?1 AND concept_id = ?2",
                    params![learner_id, profile.selected_concept],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?)),
                ) {
                    profile.difficulty_index = level.clamp(0, 2) as usize;
                    profile.streak = streak.max(0) as u32;
                    profile.wrong_streak = wrong_streak.max(0) as u32;
                }
                Ok(profile)
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                Err(AppError(format!("practice learner not found: {learner_id}")))
            }
            Err(error) => Err(error.into()),
        }
    }

    fn view(&self, learner_id: &str, feedback: Option<Feedback>) -> Result<SessionView, AppError> {
        let stored = self.load_state(learner_id)?;
        let card = if stored.phase == Phase::Done {
            None
        } else {
            let concept = self.catalog.concept(stored.concept_index)?;
            let piece = self.catalog.piece(stored.concept_index, stored.phase)?;
            let reason = self.latest_reason(learner_id)?;
            Some(card_view(
                concept,
                piece,
                stored.concept_index,
                self.catalog.concepts.len(),
                stored.phase,
                &reason,
                stored.error_streak,
                stored.switched,
            ))
        };
        Ok(SessionView {
            learner_id: learner_id.to_string(),
            all_done: stored.phase == Phase::Done,
            card,
            feedback,
            dashboard: self.dashboard_for(learner_id)?,
        })
    }

    fn dashboard_for(&self, learner_id: &str) -> Result<Dashboard, AppError> {
        let stored = self.load_state(learner_id)?;
        let mut mastery = Vec::new();
        for (index, concept) in self.catalog.concepts.iter().enumerate() {
            let retention_correct = self.retention_result(learner_id, &concept.id)?;
            let (practice_correct, practice_attempts) = self.practice_counts(learner_id, &concept.id)?;
            let status = if let Some(true) = retention_correct {
                "retained"
            } else if let Some(false) = retention_correct {
                "missed"
            } else if stored.phase != Phase::Done && index == stored.concept_index {
                "current"
            } else if index < stored.concept_index || stored.phase == Phase::Done {
                "practiced"
            } else {
                "upcoming"
            };
            mastery.push(MasteryRow {
                concept_id: concept.id.clone(),
                title: concept.title.clone(),
                status: status.to_string(),
                retention_correct,
                practice_correct,
                practice_attempts,
            });
        }
        let mut decisions = Vec::new();
        let mut statement = self.db.prepare(
            "SELECT concept_id, selected_format, reason, policy_version
             FROM recommendation WHERE learner_id = ?1 ORDER BY id ASC",
        )?;
        let rows = statement.query_map(params![learner_id], |row| {
            Ok(DecisionRow {
                concept_id: row.get(0)?,
                selected_format: row.get(1)?,
                reason: row.get(2)?,
                policy_version: row.get(3)?,
            })
        })?;
        for row in rows {
            decisions.push(row?);
        }
        Ok(Dashboard { mastery, decisions })
    }

    fn retention_result(&self, learner_id: &str, concept_id: &str) -> Result<Option<bool>, AppError> {
        let value: Option<i64> = self.db.query_row(
            "SELECT correct FROM attempt
             WHERE learner_id = ?1 AND concept_id = ?2 AND format = 'retention'
             ORDER BY id DESC LIMIT 1",
            params![learner_id, concept_id],
            |row| row.get(0),
        ).ok();
        Ok(value.map(|flag| flag != 0))
    }

    fn practice_counts(&self, learner_id: &str, concept_id: &str) -> Result<(u32, u32), AppError> {
        let (correct, total): (i64, i64) = self.db.query_row(
            "SELECT COALESCE(SUM(correct), 0), COUNT(*) FROM attempt
             WHERE learner_id = ?1 AND concept_id = ?2 AND format != 'retention'",
            params![learner_id, concept_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok((correct as u32, total as u32))
    }

    fn latest_reason(&self, learner_id: &str) -> Result<String, AppError> {
        let reason: String = self.db.query_row(
            "SELECT reason FROM recommendation WHERE learner_id = ?1 ORDER BY id DESC LIMIT 1",
            params![learner_id],
            |row| row.get(0),
        )?;
        Ok(reason)
    }

    fn log(
        &self,
        learner_id: &str,
        concept_index: usize,
        selected_format: &str,
        reason: &str,
    ) -> Result<(), AppError> {
        let concept = self.catalog.concept(concept_index)?;
        self.db.execute(
            "INSERT INTO recommendation (learner_id, concept_id, selected_format, reason, policy_version, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                learner_id,
                concept.id,
                selected_format,
                reason,
                POLICY_VERSION,
                now_stamp()
            ],
        )?;
        Ok(())
    }

    fn load_state(&self, learner_id: &str) -> Result<StoredState, AppError> {
        let found = self.db.query_row(
            "SELECT concept_index, phase, error_streak, switched FROM learner_state WHERE learner_id = ?1",
            params![learner_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            },
        );
        let (index, phase, streak, switched) = match found {
            Ok(row) => row,
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                return Err(AppError(format!("learner not found: {learner_id}")));
            }
            Err(err) => return Err(err.into()),
        };
        Ok(StoredState {
            concept_index: index as usize,
            phase: Phase::parse(&phase)?,
            error_streak: streak as u32,
            switched: switched != 0,
        })
    }

    fn save_state(&self, learner_id: &str, concept_index: usize, progress: &Progress) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE learner_state
             SET concept_index = ?1, phase = ?2, error_streak = ?3, switched = ?4
             WHERE learner_id = ?5",
            params![
                concept_index as i64,
                progress.phase.as_str(),
                progress.error_streak as i64,
                progress.switched as i64,
                learner_id,
            ],
        )?;
        Ok(())
    }
}

struct StoredState {
    concept_index: usize,
    phase: Phase,
    error_streak: u32,
    switched: bool,
}

struct StoredPracticeProfile {
    selected_concept: String,
    difficulty_index: usize,
    streak: u32,
    wrong_streak: u32,
    xp: u32,
    current_card_id: Option<String>,
}

impl StoredState {
    fn progress(&self) -> Progress {
        Progress {
            phase: self.phase,
            error_streak: self.error_streak,
            switched: self.switched,
        }
    }
}

fn card_view(
    concept: &crate::cards::Concept,
    piece: &Piece,
    concept_index: usize,
    concept_count: usize,
    phase: Phase,
    reason: &str,
    error_streak: u32,
    switched: bool,
) -> CardView {
    CardView {
        id: piece.id.clone(),
        concept_id: concept.id.clone(),
        concept_title: concept.title.clone(),
        concept_index,
        concept_count,
        format: phase.format_name().to_string(),
        objective: concept.objective.clone(),
        prompt: piece.prompt.clone(),
        code: piece.code.clone(),
        analogy: piece.analogy.clone(),
        options: piece.options.clone(),
        reason: reason.to_string(),
        policy_version: POLICY_VERSION.to_string(),
        error_streak,
        switched,
    }
}

fn question_view(question: CurriculumQuestion) -> PracticeQuestionView {
    PracticeQuestionView {
        id: question.id,
        concept_id: question.concept_id,
        concept_title: question.concept_title,
        objective: question.objective,
        difficulty: question.difficulty,
        format: question.format,
        format_label: question.format_label,
        prompt: question.prompt,
        code: question.code,
        analogy: question.analogy,
        options: question.options,
    }
}

fn parse_question_id(card_id: &str) -> Result<(String, String, String), AppError> {
    let mut parts = card_id.rsplitn(3, '-');
    let format = parts.next().unwrap_or_default();
    let difficulty = parts.next().unwrap_or_default();
    let concept_id = parts.next().unwrap_or_default();
    if concept_id.is_empty()
        || !curriculum::DIFFICULTIES.contains(&difficulty)
        || !curriculum::FORMATS.contains(&format)
    {
        return Err(AppError(format!("invalid question id: {card_id}")));
    }
    Ok((concept_id.to_string(), difficulty.to_string(), format.to_string()))
}

fn stable_hash(value: &str) -> usize {
    value
        .bytes()
        .fold(2_166_136_261u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
        }) as usize
}

fn migrate(db: &Connection) -> Result<(), AppError> {
    db.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS learner (
            learner_id TEXT PRIMARY KEY,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS learner_state (
            learner_id TEXT PRIMARY KEY,
            concept_index INTEGER NOT NULL,
            phase TEXT NOT NULL,
            error_streak INTEGER NOT NULL,
            switched INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS attempt (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            learner_id TEXT NOT NULL,
            concept_id TEXT NOT NULL,
            card_id TEXT NOT NULL,
            format TEXT NOT NULL,
            correct INTEGER NOT NULL,
            option_index INTEGER NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS recommendation (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            learner_id TEXT NOT NULL,
            concept_id TEXT NOT NULL,
            selected_format TEXT NOT NULL,
            reason TEXT NOT NULL,
            policy_version TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS generated_question (
            card_id TEXT PRIMARY KEY,
            learner_id TEXT NOT NULL,
            concept_id TEXT NOT NULL,
            format TEXT NOT NULL,
            question_json TEXT NOT NULL,
            model TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS practice_profile (
            learner_id TEXT PRIMARY KEY,
            selected_concept TEXT NOT NULL,
            difficulty_index INTEGER NOT NULL DEFAULT 0,
            streak INTEGER NOT NULL DEFAULT 0,
            wrong_streak INTEGER NOT NULL DEFAULT 0,
            xp INTEGER NOT NULL DEFAULT 0,
            current_card_id TEXT,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS practice_topic_state (
            learner_id TEXT NOT NULL,
            concept_id TEXT NOT NULL,
            difficulty_index INTEGER NOT NULL DEFAULT 0,
            streak INTEGER NOT NULL DEFAULT 0,
            wrong_streak INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (learner_id, concept_id)
        );
        CREATE TABLE IF NOT EXISTS practice_served (
            learner_id TEXT NOT NULL,
            card_id TEXT NOT NULL,
            created_at TEXT NOT NULL,
            PRIMARY KEY (learner_id, card_id)
        );
        CREATE TABLE IF NOT EXISTS practice_current (
            learner_id TEXT NOT NULL,
            concept_id TEXT NOT NULL,
            current_card_id TEXT NOT NULL,
            PRIMARY KEY (learner_id, concept_id)
        );
        CREATE TABLE IF NOT EXISTS practice_attempt (
            attempt_id TEXT PRIMARY KEY,
            learner_id TEXT NOT NULL,
            card_id TEXT NOT NULL,
            concept_id TEXT NOT NULL,
            difficulty TEXT NOT NULL,
            format TEXT NOT NULL,
            option_index INTEGER NOT NULL,
            correct INTEGER NOT NULL,
            duration_ms INTEGER NOT NULL,
            created_at TEXT NOT NULL,
            UNIQUE (learner_id, card_id)
        );
        CREATE TABLE IF NOT EXISTS practice_variant (
            variant_id TEXT PRIMARY KEY,
            learner_id TEXT NOT NULL,
            concept_id TEXT NOT NULL,
            format TEXT NOT NULL,
            question_json TEXT NOT NULL,
            model TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        ",
    )?;
    Ok(())
}

fn now_stamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("learner-{nanos}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrong_index(app: &App, card_id: &str) -> usize {
        let catalog = &app.catalog;
        for concept in &catalog.concepts {
            for piece in [&concept.predict, &concept.analogy, &concept.retention] {
                if piece.id == card_id {
                    return (piece.answer_index + 1) % piece.options.len();
                }
            }
        }
        panic!("missing card {card_id}");
    }

    fn right_index(app: &App, card_id: &str) -> usize {
        for concept in &app.catalog.concepts {
            for piece in [&concept.predict, &concept.analogy, &concept.retention] {
                if piece.id == card_id {
                    return piece.answer_index;
                }
            }
        }
        panic!("missing card {card_id}");
    }

    #[test]
    fn judge_path_switches_on_second_miss_and_resets_the_next_concept() {
        let mut app = App::open_memory().unwrap();
        let started = app.start_demo().unwrap();
        let card = started.card.unwrap();
        assert_eq!(card.id, "variables-predict");
        assert_eq!(card.reason, "concept start → predict_output");

        let once = app
            .answer(&started.learner_id, &card.id, wrong_index(&app, &card.id))
            .unwrap();
        let still = once.card.unwrap();
        assert_eq!(still.id, "variables-predict");
        assert_eq!(still.error_streak, 1);
        assert!(once.feedback.unwrap().explanation.is_none());

        let twice = app
            .answer(&started.learner_id, &still.id, wrong_index(&app, &still.id))
            .unwrap();
        let analogy = twice.card.unwrap();
        assert_eq!(analogy.id, "variables-analogy");
        assert_eq!(
            twice.feedback.unwrap().reason,
            "error_streak=2 → analogy for this concept"
        );

        let after_analogy = app
            .answer(
                &started.learner_id,
                &analogy.id,
                right_index(&app, &analogy.id),
            )
            .unwrap();
        let retention = after_analogy.card.unwrap();
        assert_eq!(retention.format, "retention");

        let next = app
            .answer(
                &started.learner_id,
                &retention.id,
                right_index(&app, &retention.id),
            )
            .unwrap();
        let if_else = next.card.unwrap();
        assert_eq!(if_else.id, "if-else-predict");
        assert_eq!(if_else.reason, "concept start → predict_output");
        assert!(!if_else.switched);
        assert!(next
            .dashboard
            .decisions
            .iter()
            .any(|row| row.reason == "error_streak=2 → analogy for this concept"));
    }

    #[test]
    fn correct_answer_skips_the_analogy() {
        let mut app = App::open_memory().unwrap();
        let started = app.start_demo().unwrap();
        let card = started.card.unwrap();
        let next = app
            .answer(&started.learner_id, &card.id, right_index(&app, &card.id))
            .unwrap();
        assert_eq!(next.card.unwrap().format, "retention");
    }

    #[test]
    fn stuck_replay_uses_the_spoken_reason_and_start_wipes_state() {
        let mut app = App::open_memory().unwrap();
        let started = app.start_demo().unwrap();
        let switched = app.signal(&started.learner_id, "stuck").unwrap();
        assert_eq!(switched.card.unwrap().id, "variables-analogy");
        assert_eq!(
            switched.feedback.unwrap().reason,
            "error_streak=2 → analogy for this concept"
        );
        let restarted = app.start_demo().unwrap();
        assert_ne!(restarted.learner_id, started.learner_id);
        assert_eq!(restarted.card.unwrap().id, "variables-predict");
        assert_eq!(restarted.dashboard.decisions.len(), 1);
    }
}
