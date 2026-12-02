use crate::policy::Phase;

const RAW: &str = include_str!("../content/cards.json");
const WORD_LIMIT: usize = 80;

#[derive(Debug, Clone, serde::Deserialize)]
pub struct Piece {
    pub id: String,
    pub interaction: String,
    pub prompt: String,
    pub code: Vec<String>,
    #[serde(default)]
    pub analogy: Option<String>,
    pub options: Vec<String>,
    pub answer_index: usize,
    pub explanation: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct Concept {
    pub id: String,
    pub title: String,
    pub objective: String,
    pub predict: Piece,
    pub analogy: Piece,
    pub retention: Piece,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct Catalog {
    pub concepts: Vec<Concept>,
}

impl Catalog {
    pub fn load() -> Result<Self, String> {
        let catalog: Self = serde_json::from_str(RAW).map_err(|err| err.to_string())?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.concepts.len() != 3 {
            return Err(format!("expected 3 concepts, found {}", self.concepts.len()));
        }
        let expected = ["variables", "if_else", "for_loops"];
        for (concept, id) in self.concepts.iter().zip(expected) {
            if concept.id != id {
                return Err(format!("expected concept {id}, found {}", concept.id));
            }
            self.check_piece(concept, &concept.predict, false)?;
            self.check_piece(concept, &concept.analogy, true)?;
            self.check_piece(concept, &concept.retention, false)?;
        }
        Ok(())
    }

    fn check_piece(&self, concept: &Concept, piece: &Piece, require_analogy: bool) -> Result<(), String> {
        if piece.interaction != "choice" {
            return Err(format!("{} has more than one interaction", piece.id));
        }
        if piece.options.len() != 3 || piece.answer_index >= piece.options.len() {
            return Err(format!("{} needs one 3-choice interaction", piece.id));
        }
        if piece.code.is_empty() {
            return Err(format!("{} is missing code", piece.id));
        }
        if require_analogy && piece.analogy.as_deref().unwrap_or("").trim().is_empty() {
            return Err(format!("{} is missing the analogy", piece.id));
        }
        let words = prose_word_count(&concept.objective, piece);
        if words > WORD_LIMIT {
            return Err(format!("{} has {words} words (limit {WORD_LIMIT})", piece.id));
        }
        Ok(())
    }

    pub fn piece(&self, concept_index: usize, phase: Phase) -> Result<&Piece, String> {
        let concept = self
            .concepts
            .get(concept_index)
            .ok_or_else(|| format!("concept index {concept_index} is out of range"))?;
        let piece = match phase {
            Phase::Predict => &concept.predict,
            Phase::Analogy => &concept.analogy,
            Phase::Retention => &concept.retention,
            Phase::Done => return Err("no card after the path is finished".to_string()),
        };
        Ok(piece)
    }

    pub fn concept(&self, concept_index: usize) -> Result<&Concept, String> {
        self.concepts
            .get(concept_index)
            .ok_or_else(|| format!("concept index {concept_index} is out of range"))
    }
}

pub fn prose_word_count(objective: &str, piece: &Piece) -> usize {
    let analogy = piece.analogy.clone().unwrap_or_default();
    let options = piece.options.join(" ");
    format!(
        "{objective} {} {analogy} {} {options}",
        piece.prompt, piece.explanation
    )
    .split_whitespace()
    .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_card_has_one_interaction_and_stays_under_80_words() {
        let catalog = Catalog::load().unwrap();
        assert_eq!(catalog.concepts.len(), 3);
        for concept in &catalog.concepts {
            for piece in [&concept.predict, &concept.analogy, &concept.retention] {
                assert_eq!(piece.interaction, "choice", "{}", piece.id);
                assert_eq!(piece.options.len(), 3, "{}", piece.id);
                let words = prose_word_count(&concept.objective, piece);
                assert!(
                    words <= 80,
                    "{} has {words} words",
                    piece.id
                );
            }
        }
    }
}
