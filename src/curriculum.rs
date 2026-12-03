use serde::{Deserialize, Serialize};

const RAW: &str = include_str!("../content/curriculum.json");

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Curriculum {
    pub concepts: Vec<Concept>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Concept {
    pub id: String,
    pub title: String,
    pub objective: String,
    #[serde(default)]
    pub prerequisites: Vec<String>,
    pub levels: Vec<Level>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Level {
    pub difficulty: String,
    pub code: Vec<String>,
    pub expected_output: String,
    pub wrong_outputs: Vec<String>,
    pub analogy: String,
    pub analogy_answer: String,
    pub analogy_wrong: Vec<String>,
    pub takeaway: String,
    pub takeaway_wrong: Vec<String>,
    pub fill_code: Vec<String>,
    pub fill_answer: String,
    pub fill_wrong: Vec<String>,
    pub explanation: String,
    pub wrong_predict: String,
    pub wrong_analogy: String,
    pub wrong_takeaway: String,
    pub wrong_fill: String,
    pub insight: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Question {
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
    pub answer_index: usize,
    pub explanation: String,
    pub wrong_feedback: String,
    pub insight: String,
}

impl Curriculum {
    pub fn load() -> Result<Self, String> {
        let value: Self = serde_json::from_str(RAW).map_err(|error| error.to_string())?;
        value.validate()?;
        Ok(value)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.concepts.len() != 8 {
            return Err(format!("expected 8 Python concepts, found {}", self.concepts.len()));
        }
        for concept in &self.concepts {
            if concept.levels.len() != 3 {
                return Err(format!("{} must have three difficulty levels", concept.id));
            }
            for level in &concept.levels {
                for format in ["predict", "analogy", "code_first", "fill_blank"] {
                    self.question(&concept.id, &level.difficulty, format, "validator")?;
                }
            }
        }
        Ok(())
    }

    pub fn question(
        &self,
        concept_id: &str,
        difficulty: &str,
        format: &str,
        learner_id: &str,
    ) -> Result<Question, String> {
        let concept = self
            .concepts
            .iter()
            .find(|concept| concept.id == concept_id)
            .ok_or_else(|| format!("lesson not found: {concept_id}"))?;
        let level = concept
            .levels
            .iter()
            .find(|level| level.difficulty == difficulty)
            .ok_or_else(|| format!("difficulty not found: {difficulty}"))?;

        let (format_label, prompt, code, analogy, answer, wrong, wrong_feedback) = match format {
            "predict" => (
                "Predict the output",
                "What does this code print?",
                level.code.clone(),
                None,
                level.expected_output.clone(),
                level.wrong_outputs.clone(),
                level.wrong_predict.clone(),
            ),
            "analogy" => (
                "Make a connection",
                "Which explanation best matches what the code does?",
                level.code.clone(),
                Some(level.analogy.clone()),
                level.analogy_answer.clone(),
                level.analogy_wrong.clone(),
                level.wrong_analogy.clone(),
            ),
            "code_first" => (
                "Find the idea",
                "Which statement captures the key idea in this code?",
                level.code.clone(),
                None,
                level.takeaway.clone(),
                level.takeaway_wrong.clone(),
                level.wrong_takeaway.clone(),
            ),
            "fill_blank" => (
                "Complete the code",
                "Which value or operator belongs in the blank?",
                level.fill_code.clone(),
                None,
                level.fill_answer.clone(),
                level.fill_wrong.clone(),
                level.wrong_fill.clone(),
            ),
            other => return Err(format!("unknown question format: {other}")),
        };
        if wrong.len() != 2 {
            return Err(format!("{}-{difficulty}-{format} needs two distractors", concept.id));
        }
        let id = format!("{}-{difficulty}-{format}", concept.id);
        let correct_index = stable_slot(learner_id, &id);
        let mut options = wrong;
        options.insert(correct_index, answer);
        Ok(Question {
            id,
            concept_id: concept.id.clone(),
            concept_title: concept.title.clone(),
            objective: concept.objective.clone(),
            difficulty: difficulty.to_string(),
            format: format.to_string(),
            format_label: format_label.to_string(),
            prompt: prompt.to_string(),
            code,
            analogy,
            options,
            answer_index: correct_index,
            explanation: level.explanation.clone(),
            wrong_feedback,
            insight: level.insight.clone(),
        })
    }

    pub fn concept(&self, concept_id: &str) -> Option<&Concept> {
        self.concepts.iter().find(|concept| concept.id == concept_id)
    }
}

pub const DIFFICULTIES: [&str; 3] = ["starter", "core", "challenge"];
pub const FORMATS: [&str; 4] = ["predict", "analogy", "code_first", "fill_blank"];

fn stable_slot(learner_id: &str, card_id: &str) -> usize {
    learner_id
        .bytes()
        .chain(card_id.bytes())
        .fold(2_166_136_261u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
        }) as usize
        % 3
}

