//! The parser (Go's `cmd.go` parser): tokens to pipelines.
//!
//! - `&`, `&&`, `||` and a newline join pipelines; `|` joins the commands
//!   of one;
//! - a `( ... )` group is FLATTENED into its inner pipelines, the connector
//!   that joined the group to what came before kept on the first of them;
//! - redirects are kept off argv.
//!
//! Control-flow words (`for`, `if`, `do`, `else`) are surfaced as ordinary
//! command words, not interpreted: enough to name the programs that run.

use command_graph::{Connector, Pipeline, Redirect, SimpleCommand};

use crate::lex::Token;

/// An open group: the pipelines gathered in it so far, and the connector
/// that joined the group to what preceded it.
struct Frame {
    out: Vec<Pipeline>,
    group_conn: Connector,
}

pub(crate) struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub(crate) fn new(tokens: Vec<Token>) -> Parser {
        Parser { tokens, pos: 0 }
    }

    /// The first token left once the parse stops, if any.
    pub(crate) fn leftover(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    /// Statements separated by `&`, `&&`, `||` or a newline, until the end
    /// or a `)`, which is left for the group's parser to consume.
    ///
    /// A group nests as the text's parentheses do, so a hostile line of
    /// them would recurse here: the whole parse runs on its own stack of
    /// groups instead (`parse`).
    pub(crate) fn parse(&mut self) -> Vec<Pipeline> {
        let mut frames: Vec<Frame> = vec![Frame {
            out: Vec::new(),
            group_conn: Connector::First,
        }];
        let mut conn = Connector::First;
        loop {
            match self.peek() {
                None => {
                    // The end: close every group still open, as one that
                    // never saw its `)` is closed by the end.
                    if frames.len() == 1 {
                        break;
                    }
                    self.close(&mut frames);
                    continue;
                }
                Some(Token::RParen) => {
                    if frames.len() == 1 {
                        break; // unmatched at the top: left over
                    }
                    self.pos += 1;
                    self.close(&mut frames);
                    self.skip_redirects();
                    conn = self.separator();
                    continue;
                }
                Some(Token::LParen) => {
                    self.pos += 1;
                    frames.push(Frame {
                        out: Vec::new(),
                        group_conn: conn,
                    });
                    conn = Connector::First;
                    continue;
                }
                Some(_) => {}
            }
            let pipeline = self.pipeline(conn);
            if let Some(pipeline) = pipeline {
                frames.last_mut().expect("a frame").out.push(pipeline);
            }
            conn = self.separator();
        }
        frames.pop().expect("the top frame").out
    }

    /// Ends the innermost group: its pipelines join the frame below, the
    /// first one carrying the connector that joined the group.
    fn close(&mut self, frames: &mut Vec<Frame>) {
        let frame = frames.pop().expect("an open group");
        let mut inner = frame.out;
        if let Some(first) = inner.first_mut() {
            first.connector = frame.group_conn;
        }
        frames
            .last_mut()
            .expect("the frame below")
            .out
            .extend(inner);
    }

    /// Consumes the separator after a statement and says how it joins the
    /// next one; a `)` or the end is left, and joins nothing.
    fn separator(&mut self) -> Connector {
        let conn = match self.peek() {
            Some(Token::And) => Connector::And,
            Some(Token::Or) => Connector::Or,
            Some(Token::RParen) | None => return Connector::Sequence,
            _ => Connector::Sequence,
        };
        self.pos += 1;
        conn
    }

    /// One pipeline: commands joined by `|`.
    fn pipeline(&mut self, connector: Connector) -> Option<Pipeline> {
        let mut commands = Vec::new();
        loop {
            if let Some(command) = self.simple_command() {
                commands.push(command);
            }
            if matches!(self.peek(), Some(Token::Pipe)) {
                self.pos += 1;
                continue;
            }
            break;
        }
        (!commands.is_empty()).then_some(Pipeline {
            connector,
            commands,
        })
    }

    fn simple_command(&mut self) -> Option<SimpleCommand> {
        let mut command = SimpleCommand::default();
        let mut got = false;
        while let Some(token) = self.peek() {
            match token {
                Token::Word(text) => {
                    command.argv.push(text.clone());
                    got = true;
                    self.pos += 1;
                }
                Token::Redirect(op) => {
                    let op = op.clone();
                    self.pos += 1;
                    let mut target = String::new();
                    if let Some(Token::Word(text)) = self.peek() {
                        target = text.clone();
                        self.pos += 1;
                    }
                    command.redirects.push(Redirect { op, target });
                }
                _ => break,
            }
        }
        got.then_some(command)
    }

    /// Redirection operators and their targets with no command.
    fn skip_redirects(&mut self) {
        while matches!(self.peek(), Some(Token::Redirect(_))) {
            self.pos += 1;
            if matches!(self.peek(), Some(Token::Word(_))) {
                self.pos += 1;
            }
        }
    }
}
