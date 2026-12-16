use std::borrow::Cow;
use crate::compiling::Token;
use crate::compiling::failing::position_info::PositionInfo;

#[cfg(feature = "serde")]
use serde::{Serialize, Deserialize};

/// Default implementation of metadata.
/// This is useful for debugging or languages that are not too demanding.
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct DefaultMetadata {
    /// Current index in the token stream
    pub index: usize,
    /// Lexem of tokens to parse
    pub expr: Vec<Token>,
    /// Optionally path of the file
    pub path: Option<String>,
    /// Code of the file
    pub code: String,
    /// Debug value that is used internally
    pub indent: Option<usize>
}

impl DefaultMetadata {
    /// Load tokens into metadata
    pub fn new(tokens: Vec<Token>, code: impl Into<String>) -> Self {
        DefaultMetadata {
            index: 0,
            expr: tokens,
            path: None,
            code: code.into(),
            indent: None
        }
    }

    /// Set path of the file (used in error messages)
    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }
}

impl Metadata for DefaultMetadata {
    fn get_token_at(&self, index: usize) -> Option<Token> {
        self.expr.get(index).cloned()
    }

    fn get_token_cow_at(&self, index: usize) -> Option<Cow<'_, Token>> {
        self.expr.get(index).map(Cow::Borrowed)
    }

    fn get_current_token_cow(&self) -> Option<Cow<'_, Token>> {
        self.expr.get(self.index).map(Cow::Borrowed)
    }

    fn set_index(&mut self, index: usize) {
        self.index = index
    }

    fn get_index(&self) -> usize {
        self.index
    }

    fn get_debug(&mut self) -> Option<usize> {
        self.indent
    }

    fn set_debug(&mut self, indent: usize) {
       self.indent = Some(indent)
    }

    fn get_path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    fn get_code(&self) -> &str {
        self.code.as_ref()
    }
}

/// Metadata for carrying information through the ASI parsing phases.
///
/// This Metadata trait should define your metadata struct with all additional data that you need
/// in order to parse the source code. If you are looking for the default implementation - look at the `DefaultMetadata`.
pub trait Metadata {
    /// Return optionally token under desired index in the lexem
    fn get_token_at(&self, index: usize) -> Option<Token>;
    /// Get current index
    fn get_index(&self) -> usize;
    /// Set current index
    fn set_index(&mut self, index: usize);
    /// Getter for debug value (debug value should be Option<usize> initialized with None)
    fn get_debug(&mut self) -> Option<usize>;
    /// Setter for debug value
    fn set_debug(&mut self, indent: usize);
    /// Getter for path of the file
    fn get_path(&self) -> Option<&str>;
    /// Getter for code of the file
    fn get_code(&self) -> &str;
    /// Get traceback
    fn get_trace(&self) -> Vec<PositionInfo> {
        vec![]
    }
    /// Optionally set logic of incrementing the index number
    fn increment_index(&mut self) {
        let index = self.get_index();
        self.set_index(index + 1);
    }
    /// Return token under current index
    fn get_current_token(&self) -> Option<Token> {
        let index = self.get_index();
        self.get_token_at(index)
    }
    /// Borrow token under desired index if supported, falling back to `get_token_at`
    fn get_token_cow_at(&self, index: usize) -> Option<Cow<'_, Token>> {
        self.get_token_at(index).map(Cow::Owned)
    }
    /// Borrow token under current index if supported, falling back to `get_current_token`
    fn get_current_token_cow(&self) -> Option<Cow<'_, Token>> {
        self.get_current_token().map(Cow::Owned)
    }
    /// Change current index by given offset
    fn offset_index(&mut self, offset: isize) {
        let index = self.get_index();
        self.set_index((index as isize + offset) as usize);
    }
}

#[cfg(test)]
mod test {
    use super::{DefaultMetadata, Metadata};
    use crate::compiling::{token, Token};

    struct LowercasingMetadata(DefaultMetadata);

    impl Metadata for LowercasingMetadata {
        fn get_token_at(&self, index: usize) -> Option<Token> {
            self.0.get_token_at(index)
        }
        fn get_index(&self) -> usize {
            self.0.get_index()
        }
        fn set_index(&mut self, index: usize) {
            self.0.set_index(index)
        }
        fn get_debug(&mut self) -> Option<usize> {
            self.0.get_debug()
        }
        fn set_debug(&mut self, indent: usize) {
            self.0.set_debug(indent)
        }
        fn get_path(&self) -> Option<&str> {
            self.0.get_path()
        }
        fn get_code(&self) -> &str {
            self.0.get_code()
        }
        fn get_current_token(&self) -> Option<Token> {
            self.0.get_current_token().map(|mut tok| {
                tok.word = tok.word.to_lowercase();
                tok
            })
        }
    }

    #[test]
    fn get_current_token_override_is_respected_by_matchers() {
        let tokens = vec![Token {
            word: "LET".to_string(),
            pos: (1, 1),
            start: 0,
        }];
        let mut meta = LowercasingMetadata(DefaultMetadata::new(tokens, "LET"));
        assert_eq!(token(&mut meta, "let").unwrap(), "let");
    }
}
