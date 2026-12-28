//! Simple error structure
//!
//! This module defines `ErrorDetails` structure which is returned as
//! an error by lexer and is used in parsing phase as well.

use crate::compiling::{Metadata, Token};

#[cfg(feature = "serde")]
use serde::{Serialize, Deserialize};

/// Store position of some error
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum Position {
    /// Explicit row and column
    Pos(usize, usize),
    /// End of file
    EOF
}

/// Struct that is used to return a simple error
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct PositionInfo {
    /// Path of the file
    pub path: Option<String>,
    /// Location of this error
    pub position: Position,
    /// Character index in the source file where this position starts
    pub start: usize,
    /// Length of the token
    pub len: usize,
    /// Additional information
    pub data: Option<String>
}

impl PositionInfo {
    /// Create a new error from scratch
    pub fn new(meta: &impl Metadata, position: Position, start: usize, len: usize) -> Self {
        let info = PositionInfo {
            position,
            path: meta.get_path().map(String::from),
            start,
            len,
            data: None
        };
        info.updated_pos(meta)
    }

    /// Create a new error at the end of file
    pub fn at_eof(meta: &impl Metadata) -> Self {
        let info = PositionInfo {
            path: meta.get_path().map(String::from),
            position: Position::EOF,
            start: 0,
            len: 0,
            data: None
        };
        info.updated_pos(meta)
    }

    /// Create a new error at given position
    pub fn at_pos(path: Option<&str>, (row, col): (usize, usize), start: usize, len: usize) -> Self {
        PositionInfo {
            path: path.map(String::from),
            position: Position::Pos(row, col),
            start,
            len,
            data: None
        }
    }

    fn updated_pos(mut self, meta: &impl Metadata) -> Self {
        let (row, col) = self.get_pos_by_file_or_code(meta.get_code());
        self.position = Position::Pos(row, col);
        self
    }

    /// Get the path to the file and return [unknown] if not supplied
    pub fn get_path(&self) -> String {
        self.path.clone().unwrap_or_else(|| "[unknown]".to_string())
    }

    /// Create an error at current position of current token by metadata
    ///
    /// This function can become handy when parsing the AST.
    /// This takes the current index stored in metadata and uses it
    /// to retrieve token stored under it in metadata's expression.
    /// Then it's position is used to express the ErrorPosition
    pub fn from_metadata(meta: &impl Metadata) -> Self {
        Self::from_token(meta, meta.get_current_token())
    }

    /// Create an error at position of the provided token
    ///
    /// This function gives you ability to store tokens
    /// and error once you finished parsing the entire expression
    pub fn from_token(meta: &impl Metadata, token_opt: Option<Token>) -> Self {
        Self::from_token_ref(meta, token_opt.as_ref())
    }

    /// Create an error at position of a borrowed token without cloning it
    pub fn from_token_ref(meta: &impl Metadata, token_opt: Option<&Token>) -> Self {
        match token_opt {
            Some(token) => PositionInfo::at_pos(
                meta.get_path(),
                token.pos,
                token.start,
                token.word.chars().count(),
            ),
            None => PositionInfo::at_eof(meta),
        }
    }

    /// Create an error at position between two tokens
    ///
    /// This function is used to create an error between two tokens
    /// which can be used to express an error in a specific range
    pub fn from_between_tokens(meta: &impl Metadata, begin: Option<Token>, end: Option<Token>) -> Self {
        if let Some(begin) = begin {
            let (row, col) = begin.pos;
            let end_pos = end.map_or(usize::MAX, |tok| tok.start);
            let len = end_pos - begin.start;
            PositionInfo::at_pos(meta.get_path(), (row, col), begin.start, len)
        } else {
            PositionInfo::from_metadata(meta)
        }
    }

    /// Create an error at position between two PositionInfo objects
    ///
    /// This function is used to create an error between two positions
    /// which can be used to express an error in a specific range
    pub fn from_between_positions(meta: &impl Metadata, begin: PositionInfo, end: PositionInfo) -> Self {
        let start_index = begin.start;
        let end_index = end.start + end.len;
        let len = end_index - start_index;
        if let Position::Pos(row, col) = begin.position {
            PositionInfo::at_pos(meta.get_path(), (row, col), start_index, len)
        } else {
            PositionInfo::at_eof(meta)
        }
    }

    /// Attach additional data in form of a string
    pub fn data<T: AsRef<str>>(mut self, data: T) -> Self {
        self.data = Some(data.as_ref().to_string());
        self
    }

    /// Get position of the error by either path or code
    pub fn get_pos_by_file_or_code(&self, code: &str) -> (usize, usize) {
        match self.position {
            Position::Pos(row, col) => (row, col),
            Position::EOF => self.get_pos_by_code(code),
        }
    }

    /// In case of EOF this function ensures you to return concrete position
    pub fn get_pos_by_code(&self, code: impl AsRef<str>) -> (usize, usize) {
        let code = code.as_ref();
        match self.position {
            Position::Pos(row, col) => {
                (row, col)
            }
            Position::EOF => {
                if code.is_empty() {
                    return (0, 0);
                }
                let bytes = code.as_bytes();
                // Strip a single trailing line terminator (\n or \r\n) to match str::lines()
                let trimmed = if bytes.last() == Some(&b'\n') {
                    let without_lf = &bytes[..bytes.len() - 1];
                    if without_lf.last() == Some(&b'\r') {
                        &without_lf[..without_lf.len() - 1]
                    } else {
                        without_lf
                    }
                } else {
                    bytes
                };
                let row = trimmed
                    .iter()
                    .fold(1usize, |acc, &b| acc + usize::from(b == b'\n'));
                let last_line_start = trimmed
                    .iter()
                    .rposition(|&b| b == b'\n')
                    .map_or(0, |i| i + 1);
                // Line terminators are ASCII, so both offsets are UTF-8 boundaries.
                // The lexer counts columns in characters, not bytes.
                let last_line_len = code[last_line_start..trimmed.len()].chars().count();
                (row, last_line_len + 1)
            }
        }
    }
}

#[cfg(test)]
mod test {
    use crate::prelude::{lexer::Lexer, DefaultMetadata, Region, Rules};
    use super::*;

    #[test]
    fn test_position_info() {
        let pos = PositionInfo::at_pos(Some("test"), (1, 1), 0, 1);
        assert_eq!(pos.get_path(), "test");
        assert_eq!(pos.get_pos_by_code("test"), (1, 1));
    }

    #[test]
    fn test_position_info_between_tokens() {
        let begin = Token { word: "begin".to_string(), pos: (1, 1), start: 0 };
        let to = Token { word: "to".to_string(), pos: (1, 7), start: 6 };
        let end = Token { word: "end".to_string(), pos: (1, 10), start: 9 };
        let meta = DefaultMetadata::new(vec![begin.clone(), to.clone(), end.clone()], "begin to end");
        let pos = PositionInfo::from_between_tokens(&meta, Some(begin.clone()), Some(end.clone()));
        assert_eq!(pos.len, end.start - begin.start);
    }

    #[test]
    fn test_position_info_between_positions() {
        let begin = PositionInfo::at_pos(Some("test"), (1, 1), 0, 5);
        let end = PositionInfo::at_pos(Some("test"), (1, 10), 9, 3);
        let meta = DefaultMetadata::new(vec![], "begin to end");
        let pos = PositionInfo::from_between_positions(&meta, begin.clone(), end.clone());
        assert_eq!(pos.start, 0);
        assert_eq!(pos.len, 12);
        assert_eq!(pos.get_pos_by_code("begin to end"), (1, 1));
    }

    #[test]
    fn test_eof_column_matches_lexer_after_unicode() {
        let code = "zażółć gęślą jaźń";
        let lexer = Lexer::new(Rules::new(vec!['!'], vec![], Region::new_global(vec![])));
        let tokens = lexer.tokenize(&format!("{code}!")).unwrap();
        let next = tokens.last().unwrap();
        assert_eq!(next.pos, (1, 18));

        let eof = PositionInfo::at_eof(&DefaultMetadata::new(vec![], code));
        assert_eq!(eof.get_pos_by_code(code), next.pos);
    }

    #[test]
    fn test_eof_position_matches_lines() {
        let eof = PositionInfo {
            path: None,
            position: Position::EOF,
            start: 0,
            len: 0,
            data: None,
        };
        let cases = [
            "",
            "\n",
            "\r\n",
            "abc",
            "abc\n",
            "abc\r\n",
            "a\nb",
            "a\nb\n",
            "a\r\nb\r\n",
            "a\r\n\r\n",
            "a\nb\r",
            "zażółć\ngęślą\njaźń",
            "a\r\n😀\r\n",
        ];
        for code in cases {
            let expected = code
                .lines()
                .enumerate()
                .last()
                .map_or((0, 0), |(row, line)| (row + 1, line.chars().count() + 1));
            assert_eq!(eof.get_pos_by_code(code), expected, "code={code:?}");
        }
    }
}
