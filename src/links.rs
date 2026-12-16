//! Web addresses in the terminal's text.
//!
//! A double-click selects a word, and `:` ends a word, so on a link it
//! would select `//example.com` without its `https:`. A double-click on a
//! link selects the whole link instead.

use alacritty_terminal::index::{Boundary, Direction, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::search::{RegexIter, RegexSearch};

/// A link: a scheme, then characters that can't end one (spaces, quotes,
/// angle brackets, control characters, as alacritty's own link hints).
const URL: &str = "(?:https?://|ftp://|file://|git://|ssh://|mailto:|magnet:)[^\u{0000}-\u{001F}\u{007F}-\u{009F}<>\"\\s{}\\^⟨⟩`]+";

/// Punctuation that ends a sentence rather than the link before it.
const TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', '\''];

/// The first and last cell of the link at `point`, if there is one. The
/// search covers the whole line `point` is on, wrapped rows included.
pub fn url_at<T>(term: &Term<T>, point: Point) -> Option<(Point, Point)> {
    let mut regex = RegexSearch::new(URL).ok()?;
    let start = term.line_search_left(point);
    let end = term.line_search_right(point);
    let m = RegexIter::new(start, end, Direction::Right, term, &mut regex).find(|m| *m.start() <= point && point <= *m.end())?;
    let (first, last) = (*m.start(), *m.end());
    let text = term.bounds_to_string(first, last);
    let trim = trailing(&text);
    let last = last.sub(term, Boundary::None, trim);
    (point <= last).then_some((first, last))
}

/// How many characters (each one cell: all are ASCII) at the end of `url`
/// are not part of it: sentence punctuation, and closing brackets
/// without an opening one in the link, as in `(see https://a.test/x)`.
fn trailing(url: &str) -> usize {
    let mut s = url;
    loop {
        let before = s.len();
        s = s.trim_end_matches(TRAILING);
        for (open, close) in [('(', ')'), ('[', ']')] {
            if s.ends_with(close) && s.matches(close).count() > s.matches(open).count() {
                s = &s[..s.len() - 1];
            }
        }
        if s.len() == before {
            return url.len() - s.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testterm::TestTerm;
    use alacritty_terminal::index::{Column, Line};

    /// The link at column `col` of the screen's first line, as text.
    fn link(text: &str, cols: usize, col: usize) -> Option<String> {
        let mut t = TestTerm::new(cols, 4, 0);
        t.feed(text);
        let (a, b) = url_at(&t.term, Point::new(Line(0), Column(col)))?;
        Some(t.term.bounds_to_string(a, b))
    }

    #[test]
    fn a_click_anywhere_in_a_link_finds_all_of_it() {
        let line = "see http://qwe.com/a?b=1&c=2 here";
        for col in [4, 8, 10, 20, 27] {
            assert_eq!(link(line, 80, col).as_deref(), Some("http://qwe.com/a?b=1&c=2"), "column {col}");
        }
        assert_eq!(link(line, 80, 2), None, "before it");
        assert_eq!(link(line, 80, 29), None, "after it");
    }

    #[test]
    fn sentence_punctuation_and_unmatched_brackets_are_left_out() {
        assert_eq!(link("go to https://a.test/x.", 80, 10).as_deref(), Some("https://a.test/x"));
        assert_eq!(link("(see https://a.test/x), ok", 80, 10).as_deref(), Some("https://a.test/x"));
        assert_eq!(link("https://en.wiki.test/Foo_(bar)", 80, 3).as_deref(), Some("https://en.wiki.test/Foo_(bar)"));
        assert_eq!(link("'https://a.test/'", 80, 3).as_deref(), Some("https://a.test/"));
        // A click on the punctuation itself is not on the link.
        assert_eq!(link("https://a.test/x.", 80, 16), None);
    }

    #[test]
    fn a_link_wrapped_over_rows_is_found_from_either_row() {
        let url = "https://example.test/a/long/path";
        assert_eq!(link(url, 20, 3).as_deref(), Some(url));
        let mut t = TestTerm::new(20, 4, 0);
        t.feed(url);
        let (a, b) = url_at(&t.term, Point::new(Line(1), Column(2))).unwrap();
        assert_eq!(t.term.bounds_to_string(a, b), url);
    }

    #[test]
    fn plain_words_with_colons_are_not_links() {
        assert_eq!(link("src/app.rs:42:10", 80, 3), None);
        assert_eq!(link("key: value", 80, 1), None);
    }
}
