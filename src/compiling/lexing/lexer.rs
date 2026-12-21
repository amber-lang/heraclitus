//!  Lexer
//!
//! This module contains the  lexer that is used to tokenize the source code

use crate::{
    compiling_rules::Rules,
    prelude::{PositionInfo, ScopingMode, SeparatorMode, Token},
};

use super::{
    compound_handler::{CompiledCompounds, CompoundHandler, CompoundReaction},
    reader::Reader,
    region_handler::{CompiledRegionTable, RegionHandler, RegionReaction},
    LexerError, LexerErrorType,
};

#[derive(Debug, Clone, PartialEq)]
struct CompiledSymbols {
    ascii_mask: u128,
    non_ascii: Vec<char>,
}

impl CompiledSymbols {
    fn new(symbols: &[char]) -> Self {
        let mut ascii_mask = 0u128;
        let mut non_ascii = Vec::new();
        for &sym in symbols {
            let code = sym as u32;
            if code < 128 {
                ascii_mask |= 1u128 << code;
            } else {
                non_ascii.push(sym);
            }
        }
        CompiledSymbols {
            ascii_mask,
            non_ascii,
        }
    }

    #[inline]
    fn contains(&self, ch: char) -> bool {
        let code = ch as u32;
        if code < 128 {
            (self.ascii_mask & (1u128 << code)) != 0
        } else {
            self.non_ascii.contains(&ch)
        }
    }
}

///  Lexer
#[derive(Debug, Clone, PartialEq)]
pub struct Lexer {
    symbols: CompiledSymbols,
    regions: CompiledRegionTable,
    compounds: CompiledCompounds,
    /// Path to the lexed file
    pub path: Option<String>,
    /// Separator mode for this lexer
    pub separator_mode: SeparatorMode,
    /// Escape symbol for this lexer. Default is '\\'
    pub escape_symbol: char,
    /// Scoping mode for this lexer
    pub scoping_mode: ScopingMode,
}

struct LexState<'a> {
    word_start_byte: Option<usize>,
    word_end_byte: usize,
    is_indenting: bool,
    is_escaped: bool,
    token_start_index: usize,
    position: (usize, usize),
    reader: Reader<'a>,
    lexem: Vec<Token>,
    region_handler: RegionHandler<'a>,
    compound_handler: CompoundHandler<'a>,
}

impl Lexer {
    /// Create a new Lexer based on the compiler metadata
    pub fn new(rules: Rules) -> Self {
        Lexer {
            symbols: CompiledSymbols::new(&rules.symbols),
            regions: CompiledRegionTable::new(&rules.region_tree),
            compounds: CompiledCompounds::new(&rules.compounds),
            path: None,
            separator_mode: SeparatorMode::Manual,
            escape_symbol: '\\',
            scoping_mode: ScopingMode::Block,
        }
    }

    /// Add indentation to the lexem
    #[inline]
    fn add_indent(&self, lex_state: &mut LexState) {
        if let Some(start_byte) = lex_state.word_start_byte.take() {
            // Getting position by word here would attempt to
            // subtract with overflow since the new line character
            // technically belongs to the previous line
            let (row, _col) = lex_state.reader.get_position();
            lex_state.lexem.push(Token {
                word: lex_state
                    .reader
                    .slice(start_byte, lex_state.word_end_byte)
                    .to_owned(),
                pos: (row, 1),
                start: lex_state.token_start_index,
            });
            lex_state.position = (0, 0);
        }
    }

    /// Add word that has been completed to the lexem
    #[inline]
    fn add_word(&self, lex_state: &mut LexState) {
        if let Some(start_byte) = lex_state.word_start_byte.take() {
            lex_state.lexem.push(Token {
                word: lex_state
                    .reader
                    .slice(start_byte, lex_state.word_end_byte)
                    .to_owned(),
                pos: lex_state.position,
                start: lex_state.token_start_index,
            });
            lex_state.position = (0, 0);
        }
    }

    /// Pattern code for adding a symbol
    /// **[*]**
    #[inline]
    fn pattern_add_symbol(&self, lex_state: &mut LexState) {
        self.add_word(lex_state);
        lex_state.lexem.push(Token {
            word: lex_state
                .reader
                .slice(
                    lex_state.reader.byte_index(),
                    lex_state.reader.next_byte_index(),
                )
                .to_owned(),
            pos: lex_state.reader.get_position(),
            start: lex_state.reader.get_index(),
        });
        lex_state.position = (0, 0);
    }

    /// Pattern code for beginning a new region
    /// **[**
    #[inline]
    fn pattern_begin(&self, lex_state: &mut LexState) {
        self.add_word(lex_state);
        self.word_push(lex_state);
    }

    /// Pattern code for ending current region
    /// **]**
    #[inline]
    fn pattern_end(&self, lex_state: &mut LexState) {
        self.word_push(lex_state);
        self.add_word(lex_state);
    }

    /// Push current character to the active word slice and set token start index
    #[inline]
    fn word_push(&self, lex_state: &mut LexState) {
        if lex_state.word_start_byte.is_none() {
            lex_state.token_start_index = lex_state.reader.get_index();
            lex_state.word_start_byte = Some(lex_state.reader.byte_index());
        }
        lex_state.word_end_byte = lex_state.reader.next_byte_index();
    }

    /// Tokenize source code
    ///
    /// Run lexer and tokenize code. The result is stored in the lexem attribute
    pub fn tokenize(&self, input: &str) -> Result<Vec<Token>, LexerError> {
        let mut lex_state = LexState {
            word_start_byte: None,
            word_end_byte: 0,
            is_indenting: false,
            is_escaped: false,
            token_start_index: 0,
            position: (0, 0),
            lexem: Vec::with_capacity(input.len() / 4),
            reader: Reader::new(input),
            region_handler: RegionHandler::new(&self.regions),
            compound_handler: CompoundHandler::new(&self.compounds),
        };

        while let Some(letter) = lex_state.reader.next() {
            let region = lex_state.region_handler.get_region().unwrap();

            /****************/
            /* Set Position */
            /****************/

            // If the new position hasn't been set yet, set it
            if lex_state.position == (0, 0) {
                // If separator mode is set to Manual and the letter is a separator,
                // then skip finding a new position
                if SeparatorMode::Manual != self.separator_mode || letter != '\n' {
                    // If the region is tokenized, then check if the letter is a separator
                    if !region.tokenize || !matches!(letter, ' ' | '\t') {
                        lex_state.position = lex_state.reader.get_position();
                    }
                }
            }

            // Reaction stores the reaction of the region handler
            // Have we just opened or closed some region?
            let reaction = if lex_state.is_escaped && (!region.ignore_escaped) {
                RegionReaction::Pass
            } else {
                lex_state.region_handler.handle_region(&lex_state.reader)
            };

            lex_state.is_escaped = !lex_state.is_escaped && letter == self.escape_symbol;

            match reaction {
                // If the region has been opened
                // Finish the part that we have been parsing
                RegionReaction::Begin(tokenize) => {
                    // Also if the new region is an interpolation that tokenizes
                    // the inner content - separate the region from the content
                    if tokenize {
                        self.pattern_add_symbol(&mut lex_state);
                    }
                    // Regular region case
                    else {
                        // This is supposed to prevent overshadowing new line
                        // character if region rule opens with newline
                        if letter == '\n' {
                            // This additionally creates a new token
                            self.pattern_add_symbol(&mut lex_state);
                        }
                        // Normally start a new region
                        self.pattern_begin(&mut lex_state);
                    }
                }
                // If the region has been closed
                // Add the closing region and finish the word
                RegionReaction::End(tokenize) => {
                    // Also if the new region is an interpolation that tokenizes
                    // the inner content - separate the region from the content
                    if tokenize {
                        self.pattern_add_symbol(&mut lex_state);
                    }
                    // Regular region case
                    else {
                        // Normally close the region
                        self.pattern_end(&mut lex_state);
                        // This is supposed to prevent overshadowing new line
                        // character if region rule closes with newline
                        if letter == '\n' {
                            // This additionally creates a new token
                            self.pattern_add_symbol(&mut lex_state);
                        }
                    }
                }
                RegionReaction::Pass => {
                    let is_tokenized_region = region.tokenize;

                    match lex_state.compound_handler.handle_compound(
                        letter,
                        &lex_state.reader,
                        is_tokenized_region,
                    ) {
                        CompoundReaction::Begin => self.pattern_begin(&mut lex_state),
                        CompoundReaction::Keep => self.word_push(&mut lex_state),
                        CompoundReaction::End => self.pattern_end(&mut lex_state),
                        CompoundReaction::Pass => {
                            // Handle region scope
                            if !is_tokenized_region {
                                // Handle singleline attribute
                                if region.singleline && letter == '\n' {
                                    let pos = lex_state.reader.get_position();
                                    return Err((
                                        LexerErrorType::Singleline,
                                        PositionInfo::at_pos(
                                            self.path.as_deref(),
                                            pos,
                                            lex_state.reader.get_index(),
                                            0,
                                        )
                                        .data(&region.name),
                                    ));
                                }
                                self.word_push(&mut lex_state);
                            } else {
                                /******************/
                                /* Mode modifiers */
                                /******************/

                                // Create indent regions: '\n   '
                                if let ScopingMode::Indent = self.scoping_mode {
                                    // If we are still in the indent region - proceed
                                    if lex_state.is_indenting && matches!(letter, ' ' | '\t') {
                                        self.word_push(&mut lex_state);
                                    }
                                    // If it's the new line - start indent region
                                    if letter == '\n' {
                                        lex_state.is_indenting = true;
                                        self.pattern_begin(&mut lex_state);
                                    }
                                    // Check if the current letter
                                    // concludes current indent region
                                    if lex_state.is_indenting {
                                        if let Some(next_char) = lex_state.reader.peek() {
                                            if !matches!(next_char, ' ' | '\t') {
                                                self.add_indent(&mut lex_state);
                                                lex_state.is_indenting = false;
                                            }
                                        }
                                        continue;
                                    }
                                }
                                // Skip newline character if we want to manually insert semicolons
                                if let SeparatorMode::Manual = self.separator_mode {
                                    if letter == '\n' {
                                        self.add_word(&mut lex_state);
                                        continue;
                                    }
                                }

                                /*****************/
                                /* Regular Lexer */
                                /*****************/

                                // Skip whitespace
                                if matches!(letter, ' ' | '\t') {
                                    self.add_word(&mut lex_state);
                                }
                                // Handle special symbols
                                else if self.symbols.contains(letter) || letter == '\n' {
                                    self.pattern_add_symbol(&mut lex_state);
                                }
                                // Handle word
                                else {
                                    self.word_push(&mut lex_state);
                                }
                            }
                        }
                    }
                }
            }
        }
        self.add_word(&mut lex_state);
        // If some region exists that was not closed
        if let Some(open) = lex_state.region_handler.into_unclosed_region() {
            return Err((
                LexerErrorType::Unclosed,
                PositionInfo::at_pos(self.path.as_deref(), open.position, open.start, 0)
                    .data(open.name),
            ));
        }

        Ok(lex_state.lexem)
    }
}

#[cfg(test)]
mod test {
    use crate::compiling::ScopingMode;
    use crate::prelude::Position;
    use crate::compiling_rules::{Region, Rules};
    use crate::reg;

    #[test]
    fn unclosed_region_points_to_its_opening_delimiter() {
        let regions = reg![reg!(command as "command literal" => {
            begin: "$",
            end: "$"
        } => [
            reg!(interp as "interpolation" => {
                begin: "{",
                end: "}",
                tokenize: true
            })
        ])];
        let lexer = super::Lexer::new(Rules::new(vec![], vec![], regions));

        for (code, name, row, col, start) in [
            ("unsafe $echo\n\necho 123\necho true\n\n", "command literal", 1, 8, 7),
            ("$echo\n  {name", "interpolation", 2, 3, 8),
            ("é $echo\n  {name}", "command literal", 1, 3, 2),
        ] {
            let (kind, info) = lexer.tokenize(code).unwrap_err();
            assert!(matches!(kind, super::LexerErrorType::Unclosed));
            assert_eq!(info.data.as_deref(), Some(name));
            let Position::Pos(line, column) = info.position else {
                panic!("expected opening delimiter position");
            };
            assert_eq!((line, column, info.start), (row, col, start), "{code:?}");
        }
    }

    #[test]
    fn test_lexer_base() {
        let symbols = vec!['(', ')'];
        let regions = reg![reg!(string as "String literal" => {
            begin: "'",
            end: "'"
        } => [
            reg!(array as "Array Literal" => {
                begin: "[",
                end: "]"
            })
        ])];
        let expected = vec![
            ("let".to_string(), 1, 1),
            ("a".to_string(), 1, 5),
            ("=".to_string(), 1, 7),
            ("(".to_string(), 1, 9),
            ("12".to_string(), 1, 10),
            ("+".to_string(), 1, 13),
            ("32".to_string(), 1, 15),
            (")".to_string(), 1, 17),
        ];
        let rules = Rules::new(symbols, vec![], regions);
        let lexer = super::Lexer::new(rules);
        let mut result = vec![];
        // Simulate lexing
        let res = lexer.tokenize("let a = (12 + 32)");
        assert!(res.is_ok());
        for lex in res.unwrap() {
            result.push((lex.word, lex.pos.0, lex.pos.1));
        }
        assert_eq!(expected, result);
    }

    #[test]
    fn test_lexer_string_interp() {
        let symbols = vec!['(', ')'];
        let regions = reg![reg!(string_literal as "String literal" => {
            begin: "'",
            end: "'"
        } => [
            reg!(string_interp as "String interpolation" => {
                begin: "{",
                end: "}",
                tokenize: true
            } ref global)
        ])];
        let expected = vec![
            ("let".to_string(), 1, 1),
            ("a".to_string(), 1, 5),
            ("=".to_string(), 1, 7),
            ("'this ".to_string(), 1, 9),
            ("{".to_string(), 1, 15),
            ("'is ".to_string(), 1, 16),
            ("{".to_string(), 1, 20),
            ("adjective".to_string(), 1, 21),
            ("}".to_string(), 1, 30),
            (" long'".to_string(), 1, 31),
            ("}".to_string(), 1, 37),
            (" 🎉 text'".to_string(), 1, 38),
        ];
        let rules = Rules::new(symbols, vec![], regions);

        let lexer = super::Lexer::new(rules);
        let mut result = vec![];
        // Simulate lexing
        let res = lexer.tokenize("let a = 'this {'is {adjective} long'} 🎉 text'");
        assert!(res.is_ok());
        for lex in res.unwrap() {
            result.push((lex.word, lex.pos.0, lex.pos.1));
        }
        assert_eq!(expected, result);
    }

    #[test]
    fn test_lexer_indent_scoping_mode() {
        let symbols = vec![':'];
        let regions = reg![];
        let expected = vec![
            ("if".to_string(), (1, 1), 0),
            ("condition".to_string(), (1, 4), 3),
            (":".to_string(), (1, 13), 12),
            ("\n    ".to_string(), (2, 1), 13),
            ("if".to_string(), (2, 5), 18),
            ("subcondition".to_string(), (2, 8), 21),
            (":".to_string(), (2, 20), 33),
            ("\n        ".to_string(), (3, 1), 34),
            ("pass".to_string(), (3, 9), 43),
        ];
        let rules = Rules::new(symbols, vec![], regions);

        let mut lexer = super::Lexer::new(rules);
        lexer.scoping_mode = ScopingMode::Indent;
        let mut result = vec![];
        // Simulate lexing
        let res = lexer
            .tokenize(&["if condition:", "    if subcondition:", "        pass"].join("\n"));
        assert!(res.is_ok());
        for lex in res.unwrap() {
            result.push((lex.word, (lex.pos.0, lex.pos.1), lex.start));
        }
        assert_eq!(expected, result);
    }

    #[test]
    fn test_lexer_manual_separator_mode() {
        let symbols = vec![';', '+', '='];
        let regions = reg![];
        let expected = vec![
            ("let".to_string(), 1, 1),
            ("age".to_string(), 1, 5),
            ("=".to_string(), 1, 9),
            ("12".to_string(), 1, 11),
            ("+".to_string(), 2, 1),
            ("12".to_string(), 3, 1),
            (";".to_string(), 3, 3),
        ];
        let rules = Rules::new(symbols, vec![], regions);
        let lexer = super::Lexer::new(rules);
        let mut result = vec![];
        // Simulate lexing
        let res = lexer.tokenize(&["let age = 12", "+", "12;"].join("\n"));
        assert!(res.is_ok());
        for lex in res.unwrap() {
            result.push((lex.word, lex.pos.0, lex.pos.1));
        }
        assert_eq!(expected, result);
    }

    #[test]
    fn test_lexer_multiline_regions() {
        let symbols = vec![';', '+', '='];
        let regions = reg![reg!(string as "String" => {
            begin: "'",
            end: "'"
        })];
        let expected = vec![("'this\nis\na\nmultiline\nstring'".to_string(), 1, 1)];
        let rules = Rules::new(symbols, vec![], regions);
        let lexer = super::Lexer::new(rules);
        let mut result = vec![];
        // Simulate lexing
        let res = lexer.tokenize(&["'this", "is", "a", "multiline", "string'"].join("\n"));
        assert!(res.is_ok());
        for lex in res.unwrap() {
            result.push((lex.word, lex.pos.0, lex.pos.1));
        }
        assert_eq!(expected, result);
    }

    #[test]
    fn test_lexer_escaped_regions() {
        let symbols = vec![';', '+', '='];
        let regions = reg![reg!(string as "String" => {
            begin: "\"",
            end: "\""
        })];
        let expected = vec![("\"this is \\\"escaped\\\" string\"".to_string(), 1, 1)];
        let rules = Rules::new(symbols, vec![], regions);
        let lexer = super::Lexer::new(rules);
        let mut result = vec![];
        // Simulate lexing
        let res = lexer.tokenize(&["\"this is \\\"escaped\\\" string\""].join("\n"));
        assert!(res.is_ok());
        for lex in res.unwrap() {
            result.push((lex.word, lex.pos.0, lex.pos.1));
        }
        assert_eq!(expected, result);
    }
    
    #[test]
    fn test_lexer_ignored_escaped_regions() {
        let symbols = vec![';', '+', '='];
        let mut regions = reg![
            reg!(module as "Comment" => {
                begin: "//",
                end: "\n"
            }),
            reg!(module as "String" => {
                begin: "\"",
                end: "\""
            })
        ];
        regions.interp[0].ignore_escaped = true;
        let expected = vec![("// comment \\\n".to_string(), 1, 1), ("\n".to_string(), 1, 13), ("// not same region\n".to_string(), 2, 1), ("\n".to_string(), 2, 19)];
        let rules = Rules::new(symbols, vec![], regions);
        let lexer = super::Lexer::new(rules);
        let mut result = vec![];
        // Simulate lexing
        let res = lexer.tokenize(&["// comment \\", "// not same region\n"].join("\n"));
        for lex in res.unwrap() {
            result.push((lex.word, lex.pos.0, lex.pos.1));
        }
        assert_eq!(expected, result);
    }

    // Test if comments are tokenized in the string (it should not be)
    #[test]
    fn test_lexer_tokenized_regions() {
        let symbols = vec!['/', '"', '{', '}'];
        let regions = reg![
            reg!(string as "String" => {
                begin: "\"",
                end: "\"",
                tokenize: true
            } => [
                reg!(str_interp as "string interpolation" => {
                    begin: "{",
                    end: "}",
                    tokenize: true
                } ref global)
            ]),
            reg!(comment as "Comment" => {
                begin: "//",
                end: "\n",
                allow_unclosed_region: true
            })
        ];
        let compounds = vec![('/', '/')];
        let rules = Rules::new(symbols, compounds, regions);
        let lexer = super::Lexer::new(rules);

        let text = r#""\{should not be interpolated // should not be a comment}""#;

        let res = lexer.tokenize(&[text].join("\n"));
        assert!(res.is_ok());

        let mut result = vec![];
        for lex in res.unwrap() {
            result.push((lex.word, lex.pos.0, lex.pos.1));
        }

        let expected = vec![
            ("\"", 1, 1),
            ("\\", 1, 2),
            ("{", 1, 3),
            ("should", 1, 4),
            ("not", 1, 11),
            ("be", 1, 15),
            ("interpolated", 1, 18),
            ("//", 1, 31),
            ("should", 1, 34),
            ("not", 1, 41),
            ("be", 1, 45),
            ("a", 1, 48),
            ("comment", 1, 50),
            ("}", 1, 57),
            ("\"", 1, 58),
        ].iter().map(|(word, row, col)| (word.to_string(), *row, *col)).collect::<Vec<_>>();

        assert_eq!(result, expected);
    }

    #[test]
    fn test_lexer_utf8_symbols_compounds_and_regions() {
        let symbols = vec!['§', '(', ')', '+'];
        let compounds = vec![('—', '—'), ('=', '='), ('+', 'é')];
        let regions = reg![reg!(quote as "Guillemet" => {
            begin: "«",
            end: "»"
        })];
        let rules = Rules::new(symbols, compounds, regions);
        let lexer = super::Lexer::new(rules);

        let tokens = lexer.tokenize("é§(a == b —— +é «héllo»)").unwrap();
        let actual: Vec<(&str, (usize, usize), usize)> = tokens
            .iter()
            .map(|t| (t.word.as_str(), t.pos, t.start))
            .collect();
        assert_eq!(
            actual,
            vec![
                ("é", (1, 1), 0),
                ("§", (1, 2), 1),
                ("(", (1, 3), 2),
                ("a", (1, 4), 3),
                ("==", (1, 6), 5),
                ("b", (1, 9), 8),
                ("——", (1, 11), 10),
                ("+é", (1, 14), 13),
                ("«héllo»", (1, 17), 16),
                (")", (1, 24), 23),
            ]
        );
    }

    #[test]
    fn test_lexer_non_global_root_trailing_input_does_not_panic() {
        let root = Region::new("root", "Root", "«", "»", vec![], None);
        let lexer = super::Lexer::new(Rules::new(vec![], vec![], root));

        let (kind, info) = lexer.tokenize("»x").unwrap_err();
        assert!(matches!(kind, super::LexerErrorType::Unclosed));
        assert_eq!(info.data.as_deref(), Some("Root"));
    }

    #[test]
    fn test_lexer_singleline_and_unclosed_errors() {
        let regions = reg![reg!(string as "String" => {
            begin: "\"",
            end: "\"",
            singleline: true
        })];
        let lexer = super::Lexer::new(Rules::new(vec![], vec![], regions));

        let (kind, info) = lexer.tokenize("\"line1\nline2\"").unwrap_err();
        assert!(matches!(kind, super::LexerErrorType::Singleline));
        assert_eq!(info.data.as_deref(), Some("String"));

        let (kind, info) = lexer.tokenize("\"unclosed").unwrap_err();
        assert!(matches!(kind, super::LexerErrorType::Unclosed));
        assert_eq!(info.data.as_deref(), Some("String"));
    }
}
