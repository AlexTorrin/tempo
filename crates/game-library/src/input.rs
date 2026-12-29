use crate::{BatchError, MAX_GAMES, Problem};
use pgn_reader::SanPlus;

// Keep separators in the preceding record. A blank line between headers and
// moves is not a game boundary; blank lines inside brace comments are data.
pub(super) fn frames(source: &str) -> Result<Vec<&str>, BatchError> {
    let mut frames = Vec::new();
    let mut start = 0;
    let mut offset = 0;
    let mut moves = false;
    let mut comment = false;
    let last_close = source.rfind('}');
    let mut separated = false;
    for line in source.split_inclusive('\n') {
        let text = line.trim_start_matches('\u{feff}').trim();
        // Only recover when the comment cannot possibly close. A real tag
        // inside a well-formed comment must never start another game.
        if comment && text.is_empty() && last_close.is_none_or(|end| end < offset) {
            comment = false;
        }
        if !comment && !text.starts_with('%') {
            if text.is_empty() {
                separated |= moves;
            } else if separated || (moves && text.starts_with('[')) {
                frames.push(&source[start..offset]);
                if frames.len() >= MAX_GAMES {
                    return Err(BatchError::TooManyGames);
                }
                start = offset;
                moves = false;
                separated = false;
            }
        }
        if comment || !text.starts_with(['[', '%', ';']) && !text.is_empty() {
            moves = true;
            comment = in_comment(line, comment);
        }
        offset += line.len();
    }
    if source.trim_start_matches('\u{feff}').trim().is_empty() {
        return Err(BatchError::Empty);
    }
    frames.push(&source[start..]);
    Ok(frames)
}

fn in_comment(line: &str, mut open: bool) -> bool {
    for byte in line.bytes() {
        match (open, byte) {
            (false, b';') => break,
            (false, b'{') => open = true,
            (true, b'}') => open = false,
            _ => {}
        }
    }
    open
}

/// pgn-reader deliberately skips unknown tokens. Check the original stream
/// alongside its callbacks so even an ignored trailing token fails the game.
pub(super) struct Audit<'a>(pub &'a str);

impl Audit<'_> {
    fn skip(&mut self, delimiter: char) -> Result<(), Problem> {
        self.0 = self.0.split_once(delimiter).ok_or(Problem::InvalidToken)?.1;
        Ok(())
    }

    pub fn header(&mut self) -> Result<(), Problem> {
        self.space();
        if !self.0.starts_with('[') {
            return Err(Problem::Tags);
        }
        let mut escape = false;
        let mut quotes = 0;
        for (i, c) in self.0.char_indices() {
            if c == '\n' {
                break;
            }
            if !escape && c == '"' {
                quotes += 1;
            }
            if c == ']' && quotes == 2 {
                self.0 = &self.0[i + 1..];
                return Ok(());
            }
            escape = !escape && c == '\\';
        }
        Err(Problem::Tags)
    }

    fn space(&mut self) {
        loop {
            self.0 = self.0.trim_start();
            if !self.0.starts_with([';', '%']) {
                break;
            }
            self.0 = self.0.split_once('\n').map_or("", |(_, tail)| tail);
        }
    }

    pub fn next(&mut self) -> Result<&str, Problem> {
        loop {
            self.space();
            if self.0.starts_with('{') {
                self.skip('}')?;
            } else if self.0.starts_with(['!', '?']) {
                self.0 = self.0.trim_start_matches(['!', '?']);
            } else if let Some(tail) = self.0.strip_prefix('$') {
                let rest = tail.trim_start_matches(|c: char| c.is_ascii_digit());
                tail[..tail.len() - rest.len()]
                    .parse::<u8>()
                    .map_err(|_| Problem::InvalidToken)?;
                self.0 = rest;
            } else {
                let rest = self.0.trim_start_matches(|c: char| c.is_ascii_digit());
                if rest.starts_with('.') {
                    self.0 = rest.trim_start_matches('.');
                } else {
                    break;
                }
            }
        }
        let len = if self.0.starts_with(['(', ')', '*']) {
            1
        } else {
            self.0
                .find(|c: char| c.is_whitespace() || "(){};!?$*".contains(c))
                .unwrap_or(self.0.len())
        };
        if len == 0 && !self.0.is_empty() {
            return Err(Problem::InvalidToken);
        }
        let (token, rest) = self.0.split_at(len);
        self.0 = rest;
        Ok(token)
    }

    pub fn check_san(&mut self, san: SanPlus) -> Result<(), Problem> {
        let token = self.next()?;
        if token.len() > chess_core::MAX_MOVE_BYTES
            || token.replace('0', "O").parse::<SanPlus>().ok() != Some(san)
        {
            return Err(Problem::InvalidToken);
        }
        Ok(())
    }
}
