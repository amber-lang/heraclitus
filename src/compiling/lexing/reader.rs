const BEGINNING: (usize, usize) = (0, 1);

pub struct Reader<'a> {
    pub code: &'a str,
    pub row: usize,
    pub col: usize,
    pub index: usize,
    byte_index: usize,
    next_byte_index: usize,
    pub new_line: bool,
}

impl<'a> Reader<'a> {
    #[inline]
    pub fn new(code: &'a str) -> Self {
        Reader {
            code,
            row: BEGINNING.0,
            col: BEGINNING.1,
            index: 0,
            byte_index: 0,
            next_byte_index: 0,
            new_line: true,
        }
    }

    #[inline]
    pub fn next_letter(&mut self) -> Option<char> {
        if self.row > 0 {
            self.index += 1;
            self.col += 1;
        }
        if self.new_line {
            self.new_line = false;
            self.row += 1;
            self.col = BEGINNING.1;
        }
        self.byte_index = self.next_byte_index;
        let bytes = self.code.as_bytes();
        if self.byte_index >= bytes.len() {
            return None;
        }
        let b = bytes[self.byte_index];
        let letter = if b < 128 {
            self.next_byte_index = self.byte_index + 1;
            b as char
        } else {
            let ch = self.code[self.byte_index..].chars().next()?;
            self.next_byte_index = self.byte_index + ch.len_utf8();
            ch
        };
        self.new_line = letter == '\n';
        Some(letter)
    }

    /// Return current character index of the string
    #[inline]
    pub fn get_index(&self) -> usize {
        self.index
    }

    /// Return byte offset of the currently processed character
    #[inline]
    pub fn byte_index(&self) -> usize {
        self.byte_index
    }

    /// Return byte offset immediately after the currently processed character
    #[inline]
    pub fn next_byte_index(&self) -> usize {
        self.next_byte_index
    }

    /// Return current position in code
    #[inline]
    pub fn get_position(&self) -> (usize, usize) {
        (self.row, self.col)
    }

    /// Return the first byte of the currently processed character
    #[inline]
    pub fn current_byte(&self) -> u8 {
        self.code.as_bytes()[self.byte_index]
    }

    /// Return the last byte of the currently processed character
    #[inline]
    pub fn current_last_byte(&self) -> u8 {
        self.code.as_bytes()[self.next_byte_index - 1]
    }

    /// Slice the source string by byte range
    #[inline]
    pub fn slice(&self, start_byte: usize, end_byte: usize) -> &'a str {
        &self.code[start_byte..end_byte]
    }

    /// Check whether the remaining source starting at the current character starts with `pat`
    #[inline]
    pub fn starts_with(&self, pat: &str) -> bool {
        self.code.as_bytes()[self.byte_index..].starts_with(pat.as_bytes())
    }

    /// Check whether the consumed source up to and including the current character ends with `pat`
    #[inline]
    pub fn ends_with(&self, pat: &str) -> bool {
        self.code.as_bytes()[..self.next_byte_index].ends_with(pat.as_bytes())
    }

    /// Show next character that is going to be consumed
    #[inline]
    pub fn peek(&self) -> Option<char> {
        let bytes = self.code.as_bytes();
        let idx = self.next_byte_index;
        if idx >= bytes.len() {
            return None;
        }
        let b = bytes[idx];
        if b < 128 {
            Some(b as char)
        } else {
            self.code[idx..].chars().next()
        }
    }

    /// Get last n characters that were processed in correct order
    /// This function includes currently processed character
    #[cfg(test)]
    #[inline]
    pub fn get_history(&self, n: usize) -> Option<&'a str> {
        if n == 0 {
            return Some("");
        }
        let consumed = &self.code[..self.next_byte_index];
        let (start, _) = consumed.char_indices().rev().nth(n - 1)?;
        Some(&consumed[start..])
    }

    /// Get next n characters that will be processed in correct order
    /// This function includes currently processed character
    #[cfg(test)]
    #[inline]
    pub fn get_future(&self, n: usize) -> Option<&'a str> {
        if n == 0 {
            return Some("");
        }
        let remaining = &self.code[self.byte_index..];
        let (offset, ch) = remaining.char_indices().nth(n - 1)?;
        Some(&remaining[..offset + ch.len_utf8()])
    }
}

impl Iterator for Reader<'_> {
    type Item = char;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.next_letter()
    }
}

#[cfg(test)]
mod test {
    #[test]
    fn letter_position() {
        let code = [
            "apple",
            "banana",
            "orange"
        ].join("\n");
        let expected = vec![
            // a      p       p       l       e       \n
            (1, 1), (1, 2), (1, 3), (1, 4), (1, 5), (1, 6),
            // b      a       n       a       n       a       \n
            (2, 1), (2, 2), (2, 3), (2, 4), (2, 5), (2, 6), (2, 7),
            // o      r       a       n       g       e
            (3, 1), (3, 2), (3, 3), (3, 4), (3, 5), (3, 6)
        ];
        let mut reader = super::Reader::new(&code);
        let mut result = vec![];
        // Simulate lexing
        while reader.next().is_some() {
            let pos = reader.get_position();
            result.push(pos);
        }
        assert_eq!(expected, result);
    }

    #[test]
    fn index_position() {
        let code = [
            "apple",
            "orange",
        ].join("\n");
        let expected = vec![
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11
        ];
        let mut reader = super::Reader::new(&code);
        let mut result = vec![];
        // Simulate lexing
        while reader.next().is_some() {
            let pos = reader.get_index();
            result.push(pos);
        }
        assert_eq!(expected, result);
    }

    #[test]
    fn correct_history_and_future() {
        const SIZE: usize = 5;
        let code = [
            "apple",
            "kiwi"
        ].join("\n");
        let expected = vec![
            "apple",
            "pple\n",
            "ple\nk",
            "le\nki",
            "e\nkiw",
            "\nkiwi"
        ];
        let mut reader = super::Reader::new(&code);
        let mut result_history = vec![];
        let mut result_future = vec![];
        // Simulate lexing
        while reader.next().is_some() {
            if let Some(history) = reader.get_history(SIZE) {
                result_history.push(history);
            }
            if let Some(future) = reader.get_future(SIZE) {
                result_future.push(future);
            }
        }
        assert_eq!(expected, result_history);
        assert_eq!(expected, result_future);
    }

    #[test]
    fn utf8_history_future_and_peek() {
        let code = "aé🎉b";
        let mut reader = super::Reader::new(code);
        let mut chars = vec![];
        let mut indices = vec![];
        let mut peeks = vec![];
        while let Some(ch) = reader.next() {
            chars.push(ch);
            indices.push(reader.get_index());
            peeks.push(reader.peek());
        }
        assert_eq!(chars, vec!['a', 'é', '🎉', 'b']);
        assert_eq!(indices, vec![0, 1, 2, 3]);
        assert_eq!(peeks, vec![Some('é'), Some('🎉'), Some('b'), None]);
    }
}
