//! Code 39 barcodes: the bars of a text as filled rectangles, for printing on
//! documents. Characters: digits, capital letters, space and `- . $ / + %`.

/// Each character as nine alternating bar and space widths (`n` narrow, `w`
/// wide), starting with a bar; three of the nine are wide.
const PATTERNS: [(char, &str); 44] = [
    ('0', "nnnwwnwnn"), ('1', "wnnwnnnnw"), ('2', "nnwwnnnnw"), ('3', "wnwwnnnnn"),
    ('4', "nnnwwnnnw"), ('5', "wnnwwnnnn"), ('6', "nnwwwnnnn"), ('7', "nnnwnnwnw"),
    ('8', "wnnwnnwnn"), ('9', "nnwwnnwnn"), ('A', "wnnnnwnnw"), ('B', "nnwnnwnnw"),
    ('C', "wnwnnwnnn"), ('D', "nnnnwwnnw"), ('E', "wnnnwwnnn"), ('F', "nnwnwwnnn"),
    ('G', "nnnnnwwnw"), ('H', "wnnnnwwnn"), ('I', "nnwnnwwnn"), ('J', "nnnnwwwnn"),
    ('K', "wnnnnnnww"), ('L', "nnwnnnnww"), ('M', "wnwnnnnwn"), ('N', "nnnnwnnww"),
    ('O', "wnnnwnnwn"), ('P', "nnwnwnnwn"), ('Q', "nnnnnnwww"), ('R', "wnnnnnwwn"),
    ('S', "nnwnnnwwn"), ('T', "nnnnwnwwn"), ('U', "wwnnnnnnw"), ('V', "nwwnnnnnw"),
    ('W', "wwwnnnnnn"), ('X', "nwnnwnnnw"), ('Y', "wwnnwnnnn"), ('Z', "nwwnwnnnn"),
    ('-', "nwnnnnwnw"), ('.', "wwnnnnwnn"), (' ', "nwwnnnwnn"), ('*', "nwnnwnwnn"),
    ('$', "nwnwnwnnn"), ('/', "nwnwnnnwn"), ('+', "nwnnnwnwn"), ('%', "nnnwnwnwn"),
];

/// Whether `text` can be encoded.
pub fn can_encode(text: &str) -> bool {
    text.chars().all(|c| c != '*' && PATTERNS.iter().any(|(p, _)| *p == c.to_ascii_uppercase()))
}

/// The bars as `(x, width)` in modules, for `*text*`; the narrow module is
/// 1 and the wide one 3, with a narrow gap between characters. `None` when a
/// character cannot be encoded.
pub fn bars(text: &str) -> Option<(Vec<(u32, u32)>, u32)> {
    if !can_encode(text) {
        return None;
    }
    let framed = format!("*{}*", text.to_ascii_uppercase());
    let mut x = 0;
    let mut bars = Vec::new();
    for (i, c) in framed.chars().enumerate() {
        if i > 0 {
            x += 1; // inter-character gap
        }
        let pattern = PATTERNS.iter().find(|(p, _)| *p == c)?.1;
        for (index, element) in pattern.chars().enumerate() {
            let width = if element == 'w' { 3 } else { 1 };
            if index % 2 == 0 {
                bars.push((x, width));
            }
            x += width;
        }
    }
    Some((bars, x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_has_three_wide_and_six_narrow_elements() {
        for (c, p) in PATTERNS {
            assert_eq!(p.len(), 9, "{c}");
            assert_eq!(p.matches('w').count(), 3, "{c}: {p}");
        }
    }

    #[test]
    fn a_text_becomes_bars_between_start_and_stop_characters() {
        let (bars, width) = bars("SI-1001").unwrap();
        // 9 characters (start, 7, stop) of five bars each.
        assert_eq!(bars.len(), 9 * 5);
        assert!(width > 9 * 12 - 20);
        assert_eq!(bars[0].0, 0, "the first bar starts at the left edge");
        assert!(bars.windows(2).all(|w| w[0].0 + w[0].1 < w[1].0), "bars never touch");
    }

    #[test]
    fn lowercase_is_accepted_and_unsupported_characters_are_not() {
        assert!(can_encode("qt-1001"));
        assert!(!can_encode("é"));
        assert!(!can_encode("a*b"));
        assert_eq!(bars("é"), None);
    }
}
