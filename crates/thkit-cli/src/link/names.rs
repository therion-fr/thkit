//! Normalisation and comparison of names (rules L-01 to L-03b of `docs/specs/spec-liens.md`).

/// Words that name no cavity (rule L-03).
const GENERIC: [&str; 29] = [
    "thconfig",
    "topo",
    "topos",
    "data",
    "survey",
    "export",
    "exports",
    "out",
    "output",
    "plan",
    "coupe",
    "elevation",
    "map",
    "maps",
    "atlas",
    "model",
    "3d",
    "cave",
    "grotte",
    "gouffre",
    "main",
    // The particles of a name: « Grotte de Bournillon » is « bournillon ».
    "de",
    "du",
    "des",
    "la",
    "le",
    "les",
    "l",
    "d",
];

/// A name split in the words that tell the cavities apart (rule L-02).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Words {
    /// Words that are neither a code nor a generic word.
    pub(crate) names: Vec<String>,
    /// Codes of cavity, such as `p9`.
    pub(crate) codes: Vec<String>,
}

impl Words {
    /// Splits a text in words (rule L-01), then in names and codes (rule L-02).
    pub(crate) fn of(text: &str) -> Self {
        let mut names = Vec::new();
        let mut codes = Vec::new();
        for word in normalize(text).split(' ').filter(|word| !word.is_empty()) {
            if GENERIC.contains(&word) {
                continue;
            }
            if is_code(word) {
                codes.push(word.to_owned());
            } else {
                names.push(word.to_owned());
            }
        }
        Self { names, codes }
    }

    /// `true` if the name can designate a cavity: it has a name word or a code (rule L-03).
    pub(crate) fn is_usable(&self) -> bool {
        !self.names.is_empty() || !self.codes.is_empty()
    }

    /// `true` if the two names have words of name, and not only codes (rule L-11).
    pub(crate) fn names_both(&self, other: &Self) -> bool {
        !self.names.is_empty() && !other.names.is_empty()
    }

    /// `true` if the two names designate the same cavity (rule L-03b).
    pub(crate) fn agrees_with(&self, other: &Self) -> bool {
        if !self.is_usable() || !other.is_usable() {
            return false;
        }
        if self.names.is_empty() || other.names.is_empty() {
            return !self.codes.is_empty() && self.codes == other.codes;
        }
        self.names == other.names
            && (self.codes.is_empty() || other.codes.is_empty() || self.codes == other.codes)
    }
}

/// Lower case, Latin accents removed, every other character cut to one space (rule L-01).
pub(crate) fn normalize(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars().flat_map(char::to_lowercase) {
        match base_letters(character) {
            Some(letters) => out.push_str(letters),
            // A combining mark (an accent written apart) belongs to the letter before it.
            None if ('\u{300}'..='\u{36f}').contains(&character) => {}
            None if character.is_alphanumeric() => out.push(character),
            None => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A code mixes letters and digits, or is three digits or more (rule L-02).
fn is_code(word: &str) -> bool {
    let digits = word.chars().filter(char::is_ascii_digit).count();
    let letters = word
        .chars()
        .filter(|character| character.is_alphabetic())
        .count();
    (digits > 0 && letters > 0) || (letters == 0 && digits >= 3)
}

/// The letters without accent for an accented Latin letter.
fn base_letters(character: char) -> Option<&'static str> {
    Some(match character {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'ç' | 'ć' | 'č' | 'ĉ' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => "i",
        'ñ' | 'ń' | 'ň' | 'ņ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' | 'ũ' | 'ŭ' => "u",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ś' | 'š' | 'ș' | 'ş' | 'ŝ' => "s",
        'ß' => "ss",
        'ț' | 'ť' => "t",
        'ğ' | 'ĝ' => "g",
        'ł' | 'ľ' | 'ĺ' => "l",
        'đ' | 'ď' => "d",
        'ř' | 'ŕ' => "r",
        'ź' | 'ż' | 'ž' => "z",
        'œ' => "oe",
        'æ' => "ae",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{GENERIC, Words, normalize};

    #[test]
    fn more_polish_and_slovak_letters_are_removed() {
        assert_eq!(normalize("Śmierdząca"), "smierdzaca");
        assert_eq!(normalize("Ľadová ďalšia ŕ"), "ladova dalsia r");
    }

    #[test]
    fn accents_written_apart_and_more_latin_letters_are_removed() {
        assert_eq!(normalize("e\u{301}cureuil"), "ecureuil");
        assert!(agree("pestera-ursilor", "Peștera Urșilor"));
        assert!(agree("Écureuil", "e\u{301}cureuil"));
    }

    #[test]
    fn every_generic_word_names_nothing() {
        for word in GENERIC {
            assert!(!Words::of(word).is_usable(), "{word}");
        }
        assert!(!Words::of("martel-3d").codes.contains(&"3d".to_owned()));
    }

    fn agree(left: &str, right: &str) -> bool {
        let (left, right) = (Words::of(left), Words::of(right));
        let result = left.agrees_with(&right);
        assert_eq!(result, right.agrees_with(&left), "{left:?} / {right:?}");
        result
    }

    #[test]
    fn normalizes_case_accents_and_separators() {
        assert_eq!(
            normalize("Gouffre de l'Écureuil_2-B"),
            "gouffre de l ecureuil 2 b"
        );
        assert_eq!(normalize("Cœur   d'Æther"), "coeur d aether");
        assert_eq!(normalize("--"), "");
    }

    #[test]
    fn splits_names_codes_and_generic_words() {
        let words = Words::of("Gouffre A2 topo-Martel 2024 123");
        assert_eq!(words.names, ["martel".to_owned()]);
        assert_eq!(words.codes, ["a2", "2024", "123"].map(str::to_owned));
    }

    #[test]
    fn a_name_without_name_word_or_code_gives_nothing() {
        assert!(!Words::of("thconfig").is_usable());
        assert!(!Words::of("Topo - Export").is_usable());
        assert!(Words::of("P9").is_usable());
        assert!(!agree("thconfig", "thconfig"));
    }

    #[test]
    fn the_examples_of_the_specification_agree() {
        for text in ["gouffre-a2", "Gouffre_A2", "a2", "A2"] {
            assert!(agree(text, "Gouffre A2"), "{text}");
        }
        assert!(agree("martel", "Gouffre Martel"));
        assert!(!agree("Gouffre A3", "Gouffre A2"));
        assert!(!agree("a3", "Gouffre A2"));
    }

    #[test]
    fn the_particles_of_a_name_are_not_words() {
        assert!(agree("bournillon", "Grotte de Bournillon"));
        assert!(agree("Gouffre de la Henne Morte", "henne-morte"));
        assert!(agree("l'Abime", "abime"));
    }

    #[test]
    fn homonyms_with_other_codes_and_other_words_do_not_agree() {
        assert!(!agree("Martel A2", "Martel A3"));
        assert!(agree("Martel", "Martel A3"));
        assert!(!agree("Martel", "Bournillon"));
        assert!(!agree("P9", "Gouffre Bournillon"));
    }

    #[test]
    fn digits_alone_are_a_code_from_three_digits() {
        assert_eq!(Words::of("grotte 12").codes, Vec::<String>::new());
        assert_eq!(Words::of("grotte 123").codes, vec!["123".to_owned()]);
        assert_eq!(Words::of("grotte 12").names, vec!["12".to_owned()]);
    }
}
