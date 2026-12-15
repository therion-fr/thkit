//! The visitor and the two traversals (rules V-03 to V-05 of `docs/specs/spec-visiteurs.md`).

use thkit_parser::SurveyNode;
use thkit_parser::tree::{Block, BlockKind, Command, FileKind, Node, SourceFile, TextLine, Typed};

use crate::corpus::{Corpus, CorpusError};

/// Where a node stands.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    /// The file.
    pub file: &'a SourceFile,
    /// The kinds of the blocks that hold the node, outermost first.
    pub blocks: &'a [BlockKind],
    /// The names of the surveys that hold the node, outermost first (rule V-02).
    pub surveys: &'a [String],
}

impl Context<'_> {
    /// `true` if the node is read as data: in a data file, or in a `source` block.
    #[must_use]
    pub fn in_data(&self) -> bool {
        self.file.kind == FileKind::Data || self.blocks.contains(&BlockKind::Source)
    }

    /// The innermost block, if any.
    #[must_use]
    pub fn innermost(&self) -> Option<BlockKind> {
        self.blocks.last().copied()
    }
}

/// An object that a traversal calls on each node. Every method does nothing by default.
#[allow(
    unused_variables,
    reason = "the default methods ignore their arguments"
)]
pub trait Visitor {
    /// Before the nodes of a file.
    fn enter_file(&mut self, file: &SourceFile) {}

    /// After the nodes of a file.
    fn leave_file(&mut self, file: &SourceFile) {}

    /// A line without a command.
    fn line(&mut self, line: &TextLine, context: &Context<'_>) {}

    /// A command. The opening and closing commands of a block come here too, with the context
    /// outside the block.
    fn command(&mut self, command: &Command, context: &Context<'_>) {}

    /// Before the nodes of a block, after its opening command; the context is outside the block.
    fn enter_block(&mut self, block: &Block, context: &Context<'_>) {}

    /// After the nodes of a block, before its closing command; the context is outside the block.
    fn leave_block(&mut self, block: &Block, context: &Context<'_>) {}

    /// A survey of the survey tree, with its full path, outermost first, itself included.
    fn survey(&mut self, survey: &SurveyNode, path: &[String]) {}
}

/// Visits the files of the corpus in the order of first reading, then the nodes of each file in
/// the order of the file. Each file is parsed when it is visited.
///
/// # Errors
///
/// [`CorpusError::Io`] if a file cannot be read.
pub fn walk_files(corpus: &Corpus, visitor: &mut impl Visitor) -> Result<(), CorpusError> {
    for file in &corpus.files {
        let tree = corpus.parse(file)?;
        walk_file(corpus, &tree, visitor);
    }
    Ok(())
}

/// Visits the nodes of the tree of one file of the corpus.
pub fn walk_file(corpus: &Corpus, file: &SourceFile, visitor: &mut impl Visitor) {
    visitor.enter_file(file);
    let mut walk = Walk {
        file,
        blocks: Vec::new(),
        surveys: corpus.context(&file.path).to_vec(),
    };
    walk.nodes(&file.nodes, visitor);
    visitor.leave_file(file);
}

/// Visits the survey tree of each project, depth first, in the order of reading.
pub fn walk_surveys(corpus: &Corpus, visitor: &mut impl Visitor) {
    for project in &corpus.projects {
        let mut path = Vec::new();
        for survey in &project.surveys {
            walk_survey(survey, &mut path, visitor);
        }
    }
}

fn walk_survey(survey: &SurveyNode, path: &mut Vec<String>, visitor: &mut impl Visitor) {
    path.push(survey.id.clone());
    visitor.survey(survey, path);
    for child in &survey.children {
        walk_survey(child, path, visitor);
    }
    path.pop();
}

struct Walk<'a> {
    file: &'a SourceFile,
    blocks: Vec<BlockKind>,
    surveys: Vec<String>,
}

impl Walk<'_> {
    fn nodes(&mut self, nodes: &[Node], visitor: &mut impl Visitor) {
        for node in nodes {
            match node {
                Node::Line(line) => visitor.line(line, &self.context()),
                Node::Command(command) => visitor.command(command, &self.context()),
                Node::Block(block) => self.block(block, visitor),
            }
        }
    }

    fn block(&mut self, block: &Block, visitor: &mut impl Visitor) {
        visitor.command(&block.open, &self.context());
        visitor.enter_block(block, &self.context());
        let survey = match block.open.typed {
            Typed::Survey { id } => block.open.arg(id).map(|arg| arg.text.clone()),
            _ => None,
        };
        let pushed = survey.is_some();
        if let Some(name) = survey {
            self.surveys.push(name);
        }
        self.blocks.push(block.kind);
        self.nodes(&block.nodes, visitor);
        self.blocks.pop();
        if pushed {
            self.surveys.pop();
        }
        visitor.leave_block(block, &self.context());
        if let Some(close) = &block.close {
            visitor.command(close, &self.context());
        }
    }

    fn context(&self) -> Context<'_> {
        Context {
            file: self.file,
            blocks: &self.blocks,
            surveys: &self.surveys,
        }
    }
}
