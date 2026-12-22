use syn::visit_mut::VisitMut;
use syn::{LitFloat, LitInt};

/// Separates the digits of long decimal literals in groups of three, as `clippy::unreadable_literal` requires: the integer
/// part from the right, the fraction from the left.
pub(crate) struct DigitSeparator;

impl DigitSeparator {
    const GROUP_DIGITS: usize = 3;
    /// Clippy's `unreadable_literal` takes a part of up to five digits as readable.
    const READABLE_DIGITS: usize = 5;

    fn group(text: &str, suffix: &str) -> Option<String> {
        let (sign, magnitude) = match text.strip_prefix('-') {
            Some(magnitude) => ("-", magnitude),
            None => ("", text),
        };
        let mantissa_and_exponent = &magnitude[..magnitude.len() - suffix.len()];

        if mantissa_and_exponent.contains(['_', 'x', 'o', 'b']) {
            return None;
        }

        let (number, exponent) = match mantissa_and_exponent.find(['e', 'E']) {
            Some(index) => mantissa_and_exponent.split_at(index),
            None => (mantissa_and_exponent, ""),
        };

        let (integer, fraction) = match number.split_once('.') {
            Some((integer, fraction)) => (integer, Some(fraction)),
            None => (number, None),
        };

        if integer.len() <= Self::READABLE_DIGITS
            && fraction.is_none_or(|fraction| fraction.len() <= Self::READABLE_DIGITS)
        {
            return None;
        }

        let mut literal = format!("{sign}{}", Self::group_integer(integer));

        if let Some(fraction) = fraction {
            literal.push('.');
            literal.push_str(&Self::group_fraction(fraction));
        }

        literal.push_str(exponent);
        literal.push_str(suffix);

        Some(literal)
    }

    fn group_integer(digits: &str) -> String {
        let mut output = String::with_capacity(digits.len() + digits.len() / Self::GROUP_DIGITS);

        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index).is_multiple_of(Self::GROUP_DIGITS) {
                output.push('_');
            }

            output.push(digit);
        }

        output
    }

    fn group_fraction(digits: &str) -> String {
        let mut output = String::with_capacity(digits.len() + digits.len() / Self::GROUP_DIGITS);

        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && index.is_multiple_of(Self::GROUP_DIGITS) {
                output.push('_');
            }

            output.push(digit);
        }

        output
    }
}

impl VisitMut for DigitSeparator {
    fn visit_lit_int_mut(&mut self, literal: &mut LitInt) {
        if let Some(text) = Self::group(&literal.to_string(), literal.suffix()) {
            *literal = LitInt::new(&text, literal.span());
        }
    }

    fn visit_lit_float_mut(&mut self, literal: &mut LitFloat) {
        if let Some(text) = Self::group(&literal.to_string(), literal.suffix()) {
            *literal = LitFloat::new(&text, literal.span());
        }
    }
}

#[cfg(test)]
#[path = "tests/literals.rs"]
mod tests;
