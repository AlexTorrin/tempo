use crate::{MAX_DEPTH, MAX_NODES, parse_pgn};
use std::{collections::BTreeMap, fmt::Write};

/// Parent indices refer to earlier rows. Imported siblings precede trials.
pub struct ExportNode {
    pub parent: Option<usize>,
    pub san: Option<String>,
    pub comments: Vec<String>,
    pub nags: Vec<u8>,
    pub trial: bool,
}

// ADR 0005 retains semicolon comments only in the immutable PGN. Replay a
// temporary brace-comment equivalent and check occurrence identity before use.
pub fn restore_line_comments(raw: &[u8], nodes: &mut [ExportNode]) -> Option<()> {
    if !raw.contains(&b';') {
        return Some(());
    }
    let mut text = String::new();
    let mut brace = false;
    for line in std::str::from_utf8(raw).ok()?.split_inclusive('\n') {
        let mut content = line;
        if brace
            || !line
                .trim_start_matches('\u{feff}')
                .trim_start()
                .starts_with(['[', '%'])
        {
            for (index, c) in line.char_indices() {
                match (brace, c) {
                    (false, '{') => brace = true,
                    (true, '}') => brace = false,
                    (false, ';') => {
                        let note = line[index + 1..].trim_end_matches(['\r', '\n']);
                        if note.contains('}') {
                            return None;
                        }
                        write!(text, "{}{{{note}}}", &line[..index]).ok()?;
                        content = "\n";
                        break;
                    }
                    _ => {}
                }
            }
        }
        text.push_str(content);
    }
    let batch = parse_pgn("line comments", &text).ok()?;
    let [record] = batch.records.as_slice() else {
        return None;
    };
    let game = record.parsed.as_ref().ok()?;
    if game.nodes.len() != nodes.iter().take_while(|n| !n.trial).count() {
        return None;
    }
    for (node, original) in nodes.iter_mut().zip(&game.nodes) {
        if node.parent != original.parent
            || node.san.as_ref() != original.played.as_ref().map(|m| &m.san)
        {
            return None;
        }
        node.comments.clone_from(&original.comments);
    }
    Some(())
}

struct Writer<'a> {
    nodes: &'a [ExportNode],
    children: Vec<Vec<usize>>,
    order: Vec<usize>,
    moves: String,
    trials: Vec<String>,
    comments: bool,
}

impl Writer<'_> {
    fn annotate(&mut self, id: usize) -> Option<()> {
        let node = &self.nodes[id];
        self.order.push(id);
        for nag in &node.nags {
            write!(self.moves, " ${nag}").ok()?;
        }
        if node.trial {
            self.trials.push((self.order.len() - 1).to_string());
        }
        if self.comments {
            for comment in &node.comments {
                if comment.contains('}') {
                    return None;
                }
                write!(self.moves, " {{{comment}}}").ok()?;
            }
        }
        Some(())
    }

    // Iterate long continuations; only nested variations consume stack.
    fn line(
        &mut self,
        mut id: usize,
        mut half: u64,
        depth: usize,
        mut siblings: bool,
    ) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        loop {
            let dots = if half.is_multiple_of(2) { "." } else { "..." };
            let san = self.nodes[id].san.as_ref()?;
            write!(self.moves, "{}{dots} {san}", half / 2).ok()?;
            self.annotate(id)?;
            if siblings {
                let parent = self.nodes[id].parent?;
                for i in 1..self.children[parent].len() {
                    self.moves.push_str(" (");
                    self.line(self.children[parent][i], half, depth + 1, false)?;
                    self.moves.push(')');
                }
            }
            let Some(&next) = self.children[id].first() else {
                return Some(());
            };
            self.moves.push('\n');
            id = next;
            half += 1;
            siblings = true;
        }
    }

    fn verify(&self, output: &str) -> Option<()> {
        let batch = parse_pgn("export", output).ok()?;
        let [record] = batch.records.as_slice() else {
            return None;
        };
        let game = record.parsed.as_ref().ok()?;
        if game.nodes.len() != self.nodes.len() {
            return None;
        }
        for (parsed, &id) in game.nodes.iter().zip(&self.order) {
            let original = &self.nodes[id];
            if parsed.parent.map(|p| self.order[p]) != original.parent
                || parsed.played.as_ref().map(|m| &m.san) != original.san.as_ref()
                || parsed.nags != original.nags
                || (self.comments && parsed.comments != original.comments)
            {
                return None;
            }
        }
        Some(())
    }
}

/// Refuse the whole export if it cannot be replayed within the import budgets.
pub fn export_pgn(
    mut tags: BTreeMap<String, String>,
    fen: &str,
    result: &str,
    nodes: &[ExportNode],
    comments: bool,
) -> Option<String> {
    if nodes.len() > MAX_NODES + 1 || nodes.first()?.parent.is_some() {
        return None;
    }
    let mut children = vec![vec![]; nodes.len()];
    for (id, node) in nodes.iter().enumerate().skip(1) {
        children[node.parent.filter(|&p| p < id)?].push(id);
    }
    let mut writer = Writer {
        nodes,
        children,
        order: vec![],
        moves: String::new(),
        trials: vec![],
        comments,
    };
    writer.annotate(0)?;
    if let Some(&first) = writer.children[0].first() {
        if !writer.moves.is_empty() {
            writer.moves.push('\n');
        }
        let mut fields = fen.split_whitespace();
        let black = fields.nth(1)? == "b";
        let number = fields.last()?.parse::<u32>().ok()?;
        writer.line(first, u64::from(number) * 2 + u64::from(black), 0, true)?;
    }
    if tags.contains_key("FEN")
        || fen != chess_core::PositionSnapshot::default().fen()
        || nodes.len() == 1
    {
        tags.insert("SetUp".into(), "1".into());
        tags.insert("FEN".into(), fen.into());
    }
    tags.insert("Result".into(), result.into());
    if !writer.trials.is_empty() {
        tags.insert("TempoHypotheses".into(), writer.trials.join(","));
    }
    let mut output = String::new();
    for key in ["Event", "Site", "Date", "Round", "White", "Black", "Result"] {
        let fallback = if key == "Date" { "????.??.??" } else { "?" };
        tag(
            &mut output,
            key,
            &tags.remove(key).unwrap_or_else(|| fallback.into()),
        )?;
    }
    for (key, value) in tags {
        tag(&mut output, &key, &value)?;
    }
    writeln!(output, "\n{} {result}", writer.moves.trim_start()).ok()?;
    writer.verify(&output)?;
    Some(output)
}

fn tag(output: &mut String, key: &str, value: &str) -> Option<()> {
    if !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || value.contains(['\n', '\r', '\0'])
    {
        return None;
    }
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    writeln!(output, "[{key} \"{escaped}\"]").ok()
}
