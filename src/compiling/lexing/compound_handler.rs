use super::reader::Reader;

#[derive(Debug, PartialEq, Eq)]
pub enum CompoundReaction {
    Begin,
    Keep,
    End,
    Pass,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledCompounds {
    ascii_left_mask: u128,
    ascii_table: [u128; 128],
    non_ascii: Vec<(char, char)>,
}

impl CompiledCompounds {
    pub fn new(word_pairs: &[(char, char)]) -> Self {
        let mut ascii_left_mask = 0u128;
        let mut ascii_table = [0u128; 128];
        let mut non_ascii = Vec::new();

        for &(left, right) in word_pairs {
            let l = left as u32;
            let r = right as u32;
            if l < 128 {
                ascii_left_mask |= 1u128 << l;
            }
            if l < 128 && r < 128 {
                ascii_table[l as usize] |= 1u128 << r;
            } else {
                non_ascii.push((left, right));
            }
        }

        CompiledCompounds {
            ascii_left_mask,
            ascii_table,
            non_ascii,
        }
    }

    #[inline]
    fn has_left(&self, left: char) -> bool {
        let l = left as u32;
        if l < 128 {
            (self.ascii_left_mask & (1u128 << l)) != 0
        } else {
            !self.non_ascii.is_empty()
        }
    }

    #[inline]
    fn matches(&self, left: char, right: char) -> bool {
        let l = left as u32;
        let r = right as u32;
        if l < 128 && r < 128 {
            (self.ascii_table[l as usize] & (1u128 << r)) != 0
        } else {
            self.non_ascii.contains(&(left, right))
        }
    }
}

pub struct CompoundHandler<'a> {
    compounds: &'a CompiledCompounds,
    is_triggered: bool,
}

// Handles compounds
impl<'a> CompoundHandler<'a> {
    #[inline]
    pub fn new(compounds: &'a CompiledCompounds) -> Self {
        CompoundHandler {
            compounds,
            is_triggered: false,
        }
    }

    // Determines what shall we do with detected compound
    #[inline]
    pub fn handle_compound(
        &mut self,
        letter: char,
        reader: &Reader,
        is_tokenize: bool,
    ) -> CompoundReaction {
        // If the region is not tokenizable, we do not need to check for compounds
        if !is_tokenize {
            self.is_triggered = false;
            return CompoundReaction::Pass;
        }
        // Check if current symbol can start any compound pair
        if self.compounds.has_left(letter) {
            if let Some(future_letter) = reader.peek() {
                if self.compounds.matches(letter, future_letter) {
                    // If we matched before as well then this means
                    // that this is a chain of compounds
                    return if self.is_triggered {
                        CompoundReaction::Keep
                    }
                    // If it's the first time, then this means
                    // that this is a beginning
                    else {
                        self.is_triggered = true;
                        CompoundReaction::Begin
                    };
                }
            }
        }
        // If we matched before and no match
        // was found - end the compound
        if self.is_triggered {
            self.is_triggered = false;
            CompoundReaction::End
        }
        // If nothing happened and we didn't
        // match before - carry on with lexing
        else {
            CompoundReaction::Pass
        }
    }
}

#[cfg(test)]
mod test {
    use super::Reader;
    use super::{CompiledCompounds, CompoundHandler, CompoundReaction};

    #[test]
    fn match_region() {
        let expected = vec![
            CompoundReaction::Pass,
            CompoundReaction::Begin,
            CompoundReaction::Keep,
            CompoundReaction::End,
            CompoundReaction::Begin,
            CompoundReaction::End,
        ];
        let code = "!<=><=".to_string();
        let mut reader = Reader::new(&code);
        let compounds = vec![('<', '='), ('=', '>')];
        let compiled = CompiledCompounds::new(&compounds);
        let mut ch = CompoundHandler::new(&compiled);
        let mut result = vec![];
        // Simulate matching compounds
        while let Some(letter) = reader.next() {
            result.push(ch.handle_compound(letter, &reader, true));
        }
        assert_eq!(expected, result);
    }
}
