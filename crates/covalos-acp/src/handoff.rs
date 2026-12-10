//! Package conversation history into a single prompt for the next agent.

pub const MAX_HANDOFF_BYTES: usize = 48_000;

const HEADER: &str = "Continue conversation with the context below.\n\nOriginal user prompt:\n";
const OMITTED: &str = "\n\n[... conversation content omitted ...]";
const USER: &str = "\n\nUser:\n";
const ASSISTANT: &str = "\nAssistant:\n";

/// One complete exchange following the original user prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Turn<'a> {
    pub user: &'a str,
    pub assistant: &'a str,
}

/// Build a prompt with the original user message and the newest complete turns.
///
/// Supply turns in chronological order. Older turns are omitted as a group when
/// they do not fit. The original prompt is shortened only when it alone would
/// exceed the byte budget available after the header and omission marker.
pub fn pack_handoff(original_prompt: &str, turns: &[Turn<'_>]) -> String {
    let budget = MAX_HANDOFF_BYTES - HEADER.len();
    let mut start = recent_start(turns, budget.saturating_sub(original_prompt.len()));
    let truncated = start != 0 || original_prompt.len() > budget;
    let mut original_end = original_prompt.len().min(budget);
    if truncated {
        let budget = budget - OMITTED.len();
        original_end = original_end.min(budget);
        while !original_prompt.is_char_boundary(original_end) {
            original_end -= 1;
        }
        start = recent_start(turns, budget - original_end);
    }

    let mut prompt = String::from(HEADER);
    prompt.push_str(&original_prompt[..original_end]);
    if truncated {
        prompt.push_str(OMITTED);
    }
    for turn in &turns[start..] {
        prompt.push_str(USER);
        prompt.push_str(turn.user);
        prompt.push_str(ASSISTANT);
        prompt.push_str(turn.assistant);
    }
    prompt
}

fn recent_start(turns: &[Turn<'_>], mut remaining: usize) -> usize {
    for (index, turn) in turns.iter().enumerate().rev() {
        let size = (USER.len() + ASSISTANT.len())
            .saturating_add(turn.user.len())
            .saturating_add(turn.assistant.len());
        if size > remaining {
            return index + 1;
        }
        remaining -= size;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_original_prompt_and_newest_complete_turns() {
        let original = "¿Puedes revisar el año y la codificación de Ã±? 🧉";
        let long_reply = "El pingüino llegó a España. 🐧 ".repeat(2_000);
        let turns = [
            Turn {
                user: "Turno antiguo",
                assistant: "Respuesta antigua",
            },
            Turn {
                user: "Turno demasiado grande",
                assistant: &long_reply,
            },
            Turn {
                user: "¿Hay algún error?",
                assistant: "Sí, en la conversión de Ã±. 🔍",
            },
            Turn {
                user: "¿Cómo quedó?",
                assistant: "¡Muy bien! 🎉",
            },
        ];
        let packed = pack_handoff(original, &turns);
        let expected = format!(
            "{HEADER}{original}{OMITTED}{USER}¿Hay algún error?{ASSISTANT}Sí, en la conversión de Ã±. 🔍{USER}¿Cómo quedó?{ASSISTANT}¡Muy bien! 🎉"
        );
        assert_eq!(packed, expected);
        assert!(packed.len() <= MAX_HANDOFF_BYTES);
        assert_eq!(std::str::from_utf8(packed.as_bytes()).unwrap(), expected);
    }

    #[test]
    fn truncates_an_oversized_prompt_at_a_utf8_boundary() {
        let phrase = "Mañana leeré sobre la codificación de Ã±. 🚀";
        let cutoff = MAX_HANDOFF_BYTES - HEADER.len() - OMITTED.len();
        let leading = cutoff - "🚀".len() + 1;
        let original = format!(
            "{}🚀{}",
            "á".repeat(leading / 2) + &" ".repeat(leading % 2),
            phrase.repeat(2_000)
        );
        let packed = pack_handoff(&original, &[]);
        assert_eq!(packed.len(), MAX_HANDOFF_BYTES - (cutoff - leading));
        assert_eq!(std::str::from_utf8(packed.as_bytes()).unwrap(), packed);
        assert_eq!(packed, format!("{HEADER}{}{OMITTED}", &original[..leading]));
    }

    #[test]
    fn uses_the_exact_byte_limit_without_omitting_fitting_text() {
        let tail = "ñáÃ±😀";
        let original = "a".repeat(MAX_HANDOFF_BYTES - HEADER.len() - tail.len()) + tail;
        let packed = pack_handoff(&original, &[]);
        assert_eq!(packed.len(), MAX_HANDOFF_BYTES);
        assert_eq!(packed, format!("{HEADER}{original}"));
    }
}
