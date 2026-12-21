use crate::compiling::failing::failure::Failure;
use crate::compiling::failing::position_info::PositionInfo;
use super::Metadata;

#[inline]
fn is_integer_word(word: &str, extend: &[char]) -> bool {
    let word = word.strip_prefix('-').unwrap_or(word);
    word.chars()
        .all(|letter| letter.is_numeric() || extend.contains(&letter))
}

#[inline]
fn is_float_word(word: &str, extend: &[char]) -> bool {
    let word = word.strip_prefix('-').unwrap_or(word);
    let mut is_frac = false;
    for letter in word.chars() {
        if letter == '.' {
            if is_frac {
                return false;
            }
            is_frac = true;
            continue;
        }
        if !(letter.is_numeric() || extend.contains(&letter)) {
            return false;
        }
    }
    true
}

/// Match variable name
///
/// Matches one token with a word that would be considered as a variable name.
/// If desired - one can extend this implementation with other chars.
pub fn variable(meta: &mut impl Metadata, extend: Vec<char>) -> Result<String, Failure> {
    let word = match meta.get_current_token_cow() {
        Some(token) => {
            let mut chars = token.word.chars();
            let valid = match chars.next() {
                Some(first) => {
                    (first.is_alphabetic() || extend.contains(&first))
                        && chars.all(|letter| letter.is_alphanumeric() || extend.contains(&letter))
                }
                None => true,
            };
            if valid {
                token.into_owned().word
            } else {
                return Err(Failure::Quiet(PositionInfo::from_token_ref(
                    meta,
                    Some(&token),
                )));
            }
        }
        None => return Err(Failure::Quiet(PositionInfo::at_eof(meta))),
    };
    meta.increment_index();
    Ok(word)
}

/// Match alphabetic word
///
/// Matches one token with a word that consists of letters only.
/// If desired - one can extend this implementation with other chars.
pub fn alphabetic(meta: &mut impl Metadata, extend: Vec<char>) -> Result<String, Failure> {
    let word = match meta.get_current_token_cow() {
        Some(token)
            if token
                .word
                .chars()
                .all(|letter| letter.is_alphabetic() || extend.contains(&letter)) =>
        {
            token.into_owned().word
        }
        Some(token) => {
            return Err(Failure::Quiet(PositionInfo::from_token_ref(
                meta,
                Some(&token),
            )))
        }
        None => return Err(Failure::Quiet(PositionInfo::at_eof(meta))),
    };
    meta.increment_index();
    Ok(word)
}

/// Match alphanumeric word
///
/// Matches one token with a word that consists of letters or numbers only.
/// If desired - one can extend this implementation with other chars.
pub fn alphanumeric(meta: &mut impl Metadata, extend: Vec<char>) -> Result<String, Failure> {
    let word = match meta.get_current_token_cow() {
        Some(token)
            if token
                .word
                .chars()
                .all(|letter| letter.is_alphanumeric() || extend.contains(&letter)) =>
        {
            token.into_owned().word
        }
        Some(token) => {
            return Err(Failure::Quiet(PositionInfo::from_token_ref(
                meta,
                Some(&token),
            )))
        }
        None => return Err(Failure::Quiet(PositionInfo::at_eof(meta))),
    };
    meta.increment_index();
    Ok(word)
}

/// Match numeric word
///
/// Matches a token of which word is a string of digits.
/// If desired - one can extend this implementation with other chars.
pub fn numeric(meta: &mut impl Metadata, extend: Vec<char>) -> Result<String, Failure> {
    let word = match meta.get_current_token_cow() {
        Some(token)
            if token
                .word
                .chars()
                .all(|letter| letter.is_numeric() || extend.contains(&letter)) =>
        {
            token.into_owned().word
        }
        Some(token) => {
            return Err(Failure::Quiet(PositionInfo::from_token_ref(
                meta,
                Some(&token),
            )))
        }
        None => return Err(Failure::Quiet(PositionInfo::at_eof(meta))),
    };
    meta.increment_index();
    Ok(word)
}

/// Match an integer
///
/// Matches a positive or negative integer.
/// If desired - one can extend this implementation with other chars.
pub fn integer(meta: &mut impl Metadata, extend: Vec<char>) -> Result<String, Failure> {
    let word = match meta.get_current_token_cow() {
        Some(token) if is_integer_word(&token.word, &extend) => token.into_owned().word,
        Some(token) => {
            return Err(Failure::Quiet(PositionInfo::from_token_ref(
                meta,
                Some(&token),
            )))
        }
        None => return Err(Failure::Quiet(PositionInfo::at_eof(meta))),
    };
    meta.increment_index();
    Ok(word)
}

/// Match a float
///
/// Matches a number that contains a floating point (has a dot in decimal notation)
/// If desired - one can extend this implementation with other chars.
pub fn float(meta: &mut impl Metadata, extend: Vec<char>) -> Result<String, Failure> {
    let word = match meta.get_current_token_cow() {
        Some(token) if is_float_word(&token.word, &extend) => token.into_owned().word,
        Some(token) => {
            return Err(Failure::Quiet(PositionInfo::from_token_ref(
                meta,
                Some(&token),
            )))
        }
        None => return Err(Failure::Quiet(PositionInfo::at_eof(meta))),
    };
    meta.increment_index();
    Ok(word)
}

/// Match a number
///
/// Matches a number that is an integer or float
/// If desired - one can extend this implementation with other chars.
pub fn number(meta: &mut impl Metadata, extend: Vec<char>) -> Result<String, Failure> {
    let word = match meta.get_current_token_cow() {
        Some(token)
            if is_integer_word(&token.word, &extend) || is_float_word(&token.word, &extend) =>
        {
            token.into_owned().word
        }
        Some(token) => {
            return Err(Failure::Quiet(PositionInfo::from_token_ref(
                meta,
                Some(&token),
            )))
        }
        None => return Err(Failure::Quiet(PositionInfo::at_eof(meta))),
    };
    meta.increment_index();
    Ok(word)
}
