use crate::{Game, MAX_DEPTH, Node, Problem, input::Audit};
use chess_core::{MAX_LINE_PLIES, PositionSnapshot};
use pgn_reader::{Nag, Outcome, RawComment, RawTag, Reader, SanPlus, Skip, Visitor};
use std::{
    collections::BTreeMap,
    ops::ControlFlow::{self, Break, Continue},
};

pub(super) fn single(raw: &str, fen: bool) -> Parsed {
    let position = if fen {
        PositionSnapshot::from_fen(raw.trim()).map_err(|e| (0, Problem::Chess(e)))?
    } else {
        PositionSnapshot::default()
    };
    let mut tree = Tree::new(Tags::new(), position, "*".into());
    if !fen {
        for (index, token) in raw.split_whitespace().enumerate() {
            tree.add(token).map_err(|problem| (index + 1, problem))?;
        }
    }
    Ok(tree.game)
}
type Parsed = Result<Game, (usize, Problem)>;
type Flow<T = ()> = ControlFlow<Parsed, T>;
type Tags = BTreeMap<String, String>;

struct Import<'a> {
    audit: Audit<'a>,
    remaining: &'a mut usize,
    ply: usize,
}

pub(super) fn parse(raw: &str, remaining: &mut usize) -> Parsed {
    let text = raw.trim_start_matches('\u{feff}').trim();
    let mut import = Import {
        audit: Audit(text),
        remaining,
        ply: 0,
    };
    // Keep multi-byte comments intact, including those over the default buffer.
    Reader::build(text.as_bytes())
        .with_minimum_buffer_capacity(text.len() + 1)
        .finish()
        .read_game(&mut import)
        .map_err(|_| (import.ply, Problem::InvalidToken))?
        .ok_or((0, Problem::Empty))?
}

struct Tree {
    game: Game,
    cursor: usize,
    resume: Vec<usize>,
    ended: bool,
    annotation_count: usize,
}

impl Tree {
    fn new(tags: Tags, position: PositionSnapshot, result: String) -> Self {
        let nodes = vec![Node {
            position,
            played: None,
            ply: 0,
            parent: None,
            children: vec![],
            comments: vec![],
            nags: vec![],
        }];
        Tree {
            game: Game {
                tags,
                nodes,
                result,
            },
            cursor: 0,
            resume: vec![],
            ended: false,
            annotation_count: 0,
        }
    }

    fn current(&self) -> &Node {
        &self.game.nodes[self.cursor]
    }

    fn add(&mut self, san: &str) -> Result<(), Problem> {
        let parent = self.cursor;
        let ply = self.current().ply + 1;
        if ply > MAX_LINE_PLIES {
            return Err(Problem::NodeLimit);
        }
        let (position, played) = self
            .current()
            .position
            .play_san(san)
            .map_err(Problem::Chess)?;
        self.cursor = self.game.nodes.len();
        self.game.nodes[parent].children.push(self.cursor);
        self.game.nodes.push(Node {
            position,
            played: Some(played),
            ply,
            parent: Some(parent),
            children: vec![],
            comments: vec![],
            nags: vec![],
        });
        Ok(())
    }

    fn annotation(&mut self) -> Flow<&mut Node> {
        self.annotation_count += 1;
        if self.annotation_count > 10_000 {
            return Break(Err((self.current().ply, Problem::NodeLimit)));
        }
        Continue(&mut self.game.nodes[self.cursor])
    }
}

fn root(tags: &Tags) -> Result<PositionSnapshot, Problem> {
    if tags
        .get("Variant")
        .is_some_and(|v| !v.eq_ignore_ascii_case("standard"))
    {
        return Err(Problem::Tags);
    }
    match (tags.get("SetUp").map(String::as_str), tags.get("FEN")) {
        (None | Some("0"), None) => Ok(PositionSnapshot::default()),
        (None | Some("1"), Some(fen)) => PositionSnapshot::from_fen(fen).map_err(Problem::Chess),
        _ => Err(Problem::Tags),
    }
}

impl Import<'_> {
    fn expect(&mut self, token: &str) -> Flow {
        if self.audit.next() != Ok(token) {
            return Break(Err((self.ply, Problem::InvalidToken)));
        }
        Continue(())
    }
}

impl Visitor for Import<'_> {
    type Tags = Tags;
    type Movetext = Tree;
    type Output = Parsed;

    fn begin_tags(&mut self) -> Flow<Tags> {
        Continue(Tags::new())
    }

    fn tag(&mut self, tags: &mut Tags, name: &[u8], value: RawTag<'_>) -> Flow {
        if tags.len() >= 256 || self.audit.header().is_err() {
            return Break(Err((0, Problem::Tags)));
        }
        let name = String::from_utf8_lossy(name).trim().to_owned();
        if name.is_empty()
            || tags
                .insert(name, value.decode_utf8_lossy().into_owned())
                .is_some()
        {
            return Break(Err((0, Problem::Tags)));
        }
        Continue(())
    }

    fn begin_movetext(&mut self, tags: Tags) -> Flow<Tree> {
        let position = match root(&tags) {
            Ok(pos) => pos,
            Err(error) => return Break(Err((0, error))),
        };
        let result = tags.get("Result").cloned().unwrap_or_else(|| "*".into());
        if !matches!(result.as_str(), "*" | "1-0" | "0-1" | "1/2-1/2") {
            return Break(Err((0, Problem::Result)));
        }
        self.ply = 1;
        Continue(Tree::new(tags, position, result))
    }

    fn san(&mut self, tree: &mut Tree, san: SanPlus) -> Flow {
        if tree.ended {
            return Break(Err((self.ply, Problem::Result)));
        }
        if let Err(problem) = self.audit.check_san(san) {
            return Break(Err((self.ply, problem)));
        }
        if *self.remaining == 0 {
            return Break(Err((self.ply, Problem::NodeLimit)));
        }
        *self.remaining -= 1;
        if let Err(problem) = tree.add(&san.to_string()) {
            return Break(Err((self.ply, problem)));
        }
        self.ply += 1;
        Continue(())
    }

    fn begin_variation(&mut self, tree: &mut Tree) -> Flow<Skip> {
        self.expect("(")?;
        if tree.resume.len() >= MAX_DEPTH {
            return Break(Err((self.ply, Problem::DepthLimit)));
        }
        let Some(parent) = tree.current().parent else {
            return Break(Err((self.ply, Problem::Variation)));
        };
        if tree.ended
            || tree
                .resume
                .last()
                .is_some_and(|&id| tree.game.nodes[id].parent == Some(tree.cursor))
        {
            return Break(Err((self.ply, Problem::Variation)));
        }
        tree.resume.push(tree.cursor);
        tree.cursor = parent;
        self.ply = tree.current().ply + 1;
        Continue(Skip(false))
    }

    fn end_variation(&mut self, tree: &mut Tree) -> Flow {
        self.expect(")")?;
        let Some(id) = tree.resume.pop() else {
            return Break(Err((self.ply, Problem::Variation)));
        };
        if tree.game.nodes[id].parent == Some(tree.cursor) {
            return Break(Err((self.ply, Problem::Variation)));
        }
        tree.cursor = id;
        self.ply = tree.current().ply + 1;
        Continue(())
    }

    fn comment(&mut self, tree: &mut Tree, comment: RawComment<'_>) -> Flow {
        tree.annotation()?
            .comments
            .push(String::from_utf8_lossy(comment.0).into_owned());
        Continue(())
    }

    fn nag(&mut self, tree: &mut Tree, nag: Nag) -> Flow {
        tree.annotation()?.nags.push(nag.0);
        Continue(())
    }

    fn outcome(&mut self, tree: &mut Tree, outcome: Outcome) -> Flow {
        let result = outcome.to_string();
        self.expect(&result)?;
        if tree.ended
            || !tree.resume.is_empty()
            || tree
                .game
                .tags
                .get("Result")
                .is_some_and(|tag| *tag != result)
        {
            return Break(Err((self.ply, Problem::Result)));
        }
        tree.ended = true;
        tree.game.result = result;
        Continue(())
    }

    fn end_game(&mut self, tree: Tree) -> Parsed {
        if self.audit.next() != Ok("") {
            return Err((self.ply, Problem::InvalidToken));
        }
        if !tree.resume.is_empty() {
            return Err((self.ply, Problem::Variation));
        }
        if tree.cursor == 0 && !tree.game.tags.contains_key("FEN") {
            return Err((1, Problem::Empty));
        }
        Ok(tree.game)
    }
}
