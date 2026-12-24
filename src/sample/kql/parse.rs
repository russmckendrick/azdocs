//! Tokens to a pipeline of stages. Recursive descent, one function per level
//! of precedence.

use serde_json::{Map, Value};

use super::KqlError;
use super::lex::{Token, tokens};

#[derive(Debug, Clone)]
pub(super) struct Pipeline {
    pub table: String,
    pub stages: Vec<Stage>,
}

#[derive(Debug, Clone)]
pub(super) enum Stage {
    Where(Expr),
    Project(Vec<Column>),
    Extend(Vec<Column>),
    Distinct(Vec<Column>),
    /// Expression and whether it sorts upwards.
    Order(Vec<(Expr, bool)>),
    Expand {
        column: Column,
        /// `bagexpansion=array`: a bag becomes `[key, value]` pairs.
        pairs: bool,
    },
    Join {
        keep_unmatched: bool,
        right: Pipeline,
        /// Left column, right column.
        on: Vec<(String, String)>,
    },
    Summarize {
        figures: Vec<(String, Aggregate)>,
        by: Vec<Column>,
    },
}

#[derive(Debug, Clone)]
pub(super) struct Column {
    pub name: String,
    pub value: Expr,
}

#[derive(Debug, Clone)]
pub(super) enum Aggregate {
    Count,
    CountIf(Expr),
    Sum(Expr),
}

#[derive(Debug, Clone)]
pub(super) enum Expr {
    Literal(Value),
    Span(i64),
    Column(String),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// `in` and `in~`; the flag is "ignore case".
    In(Box<Expr>, Vec<Expr>, bool),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
}

pub(super) fn parse(source: &str) -> Result<Pipeline, KqlError> {
    let mut parser = Parser {
        tokens: tokens(source)?,
        at: 0,
    };
    let pipeline = parser.pipeline()?;
    match parser.peek() {
        None => Ok(pipeline),
        Some(token) => Err(KqlError::Syntax(format!("unexpected {token:?}"))),
    }
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn next(&mut self) -> Result<Token, KqlError> {
        let token = self
            .tokens
            .get(self.at)
            .cloned()
            .ok_or_else(|| KqlError::Syntax("the query ends too early".to_owned()))?;
        self.at += 1;
        Ok(token)
    }

    fn takes(&mut self, mark: &str) -> bool {
        let found = matches!(self.peek(), Some(Token::Mark(m)) if *m == mark);
        self.at += usize::from(found);
        found
    }

    fn word(&mut self, word: &str) -> bool {
        let found = matches!(self.peek(), Some(Token::Ident(name)) if name == word);
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, mark: &str) -> Result<(), KqlError> {
        if self.takes(mark) {
            return Ok(());
        }
        Err(KqlError::Syntax(format!(
            "expected `{mark}`, found {:?}",
            self.peek()
        )))
    }

    fn ident(&mut self) -> Result<String, KqlError> {
        match self.next()? {
            Token::Ident(name) => Ok(name),
            other => Err(KqlError::Syntax(format!(
                "expected a name, found {other:?}"
            ))),
        }
    }

    fn pipeline(&mut self) -> Result<Pipeline, KqlError> {
        let table = self.ident()?.to_lowercase();
        let mut stages = Vec::new();
        while self.takes("|") {
            stages.push(self.stage()?);
        }
        Ok(Pipeline { table, stages })
    }

    fn stage(&mut self) -> Result<Stage, KqlError> {
        let name = self.ident()?;
        match name.as_str() {
            "where" => Ok(Stage::Where(self.expr()?)),
            "project" => Ok(Stage::Project(self.columns()?)),
            "extend" => Ok(Stage::Extend(self.columns()?)),
            "distinct" => Ok(Stage::Distinct(self.columns()?)),
            "order" => {
                if !self.word("by") {
                    return Err(KqlError::Syntax("`order` needs `by`".to_owned()));
                }
                let mut keys = Vec::new();
                loop {
                    let key = self.expr()?;
                    // Descending is the language's default, not a slip.
                    let up = self.word("asc");
                    if !up {
                        self.word("desc");
                    }
                    keys.push((key, up));
                    if !self.takes(",") {
                        return Ok(Stage::Order(keys));
                    }
                }
            }
            "mv" => self.expand(),
            "join" => self.join(),
            "summarize" => self.summarize(),
            other => Err(KqlError::Unsupported(format!("the operator `{other}`"))),
        }
    }

    fn expand(&mut self) -> Result<Stage, KqlError> {
        self.expect("-")?;
        if !self.word("expand") {
            return Err(KqlError::Unsupported("`mv-` other than expand".to_owned()));
        }
        let mut pairs = false;
        if self.word("bagexpansion") {
            self.expect("=")?;
            pairs = self.ident()? == "array";
        }
        let column = self.column()?;
        // A row limit guards the service, not the answer.
        if self.word("limit") {
            self.next()?;
        }
        Ok(Stage::Expand { column, pairs })
    }

    fn join(&mut self) -> Result<Stage, KqlError> {
        if !self.word("kind") {
            return Err(KqlError::Unsupported("a join without a kind".to_owned()));
        }
        self.expect("=")?;
        let keep_unmatched = match self.ident()?.as_str() {
            "leftouter" => true,
            "inner" => false,
            other => return Err(KqlError::Unsupported(format!("a `{other}` join"))),
        };
        self.expect("(")?;
        let right = self.pipeline()?;
        self.expect(")")?;
        if !self.word("on") {
            return Err(KqlError::Syntax("`join` needs `on`".to_owned()));
        }
        let mut on = Vec::new();
        loop {
            if self.takes("$") {
                let left = self.side("left")?;
                self.expect("==")?;
                self.expect("$")?;
                on.push((left, self.side("right")?));
            } else {
                let name = self.ident()?;
                on.push((name.clone(), name));
            }
            if !self.takes(",") && !self.word("and") {
                break;
            }
        }
        Ok(Stage::Join {
            keep_unmatched,
            right,
            on,
        })
    }

    fn side(&mut self, side: &str) -> Result<String, KqlError> {
        if !self.word(side) {
            return Err(KqlError::Syntax(format!("expected `${side}`")));
        }
        self.expect(".")?;
        self.ident()
    }

    fn summarize(&mut self) -> Result<Stage, KqlError> {
        let mut figures = Vec::new();
        while !self.word("by") {
            let name = self.ident()?;
            self.expect("=")?;
            let function = self.ident()?;
            self.expect("(")?;
            let figure = match function.as_str() {
                "count" => Aggregate::Count,
                "countif" => Aggregate::CountIf(self.expr()?),
                "sum" => Aggregate::Sum(self.expr()?),
                other => return Err(KqlError::Unsupported(format!("the aggregate `{other}`"))),
            };
            self.expect(")")?;
            figures.push((name, figure));
            self.takes(",");
        }
        Ok(Stage::Summarize {
            figures,
            by: self.columns()?,
        })
    }

    fn columns(&mut self) -> Result<Vec<Column>, KqlError> {
        let mut columns = vec![self.column()?];
        while self.takes(",") {
            columns.push(self.column()?);
        }
        Ok(columns)
    }

    /// `name = expression`, or a bare column that keeps its name.
    fn column(&mut self) -> Result<Column, KqlError> {
        if let (Some(Token::Ident(name)), Some(Token::Mark("="))) =
            (self.tokens.get(self.at), self.tokens.get(self.at + 1))
        {
            let name = name.clone();
            self.at += 2;
            return Ok(Column {
                name,
                value: self.expr()?,
            });
        }
        match self.expr()? {
            Expr::Column(name) => Ok(Column {
                value: Expr::Column(name.clone()),
                name,
            }),
            _ => Err(KqlError::Unsupported("a column without a name".to_owned())),
        }
    }

    fn expr(&mut self) -> Result<Expr, KqlError> {
        let mut left = self.all()?;
        while self.word("or") {
            left = Expr::Or(Box::new(left), Box::new(self.all()?));
        }
        Ok(left)
    }

    fn all(&mut self) -> Result<Expr, KqlError> {
        let mut left = self.comparison()?;
        while self.word("and") {
            left = Expr::And(Box::new(left), Box::new(self.comparison()?));
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Result<Expr, KqlError> {
        let left = self.sum()?;
        for mark in ["==", "=~", "!=", "!~", "<=", ">=", "<", ">"] {
            if self.takes(mark) {
                return Ok(Expr::Binary(mark, Box::new(left), Box::new(self.sum()?)));
            }
        }
        for word in ["contains", "endswith", "startswith"] {
            if self.word(word) {
                return Ok(Expr::Binary(word, Box::new(left), Box::new(self.sum()?)));
            }
        }
        if self.word("matches") {
            if !self.word("regex") {
                return Err(KqlError::Syntax("`matches` needs `regex`".to_owned()));
            }
            return Ok(Expr::Binary("regex", Box::new(left), Box::new(self.sum()?)));
        }
        if self.word("in") {
            let ignore_case = self.takes("~");
            self.expect("(")?;
            return Ok(Expr::In(Box::new(left), self.arguments()?, ignore_case));
        }
        Ok(left)
    }

    fn sum(&mut self) -> Result<Expr, KqlError> {
        let mut left = self.product()?;
        loop {
            let mark = if self.takes("+") {
                "+"
            } else if self.takes("-") {
                "-"
            } else {
                return Ok(left);
            };
            left = Expr::Binary(mark, Box::new(left), Box::new(self.product()?));
        }
    }

    fn product(&mut self) -> Result<Expr, KqlError> {
        let mut left = self.member()?;
        loop {
            let mark = if self.takes("*") {
                "*"
            } else if self.takes("/") {
                "/"
            } else {
                return Ok(left);
            };
            left = Expr::Binary(mark, Box::new(left), Box::new(self.member()?));
        }
    }

    fn member(&mut self) -> Result<Expr, KqlError> {
        let mut value = self.primary()?;
        loop {
            if self.takes(".") {
                value = Expr::Member(Box::new(value), self.ident()?);
            } else if self.takes("[") {
                let index = self.expr()?;
                self.expect("]")?;
                value = Expr::Index(Box::new(value), Box::new(index));
            } else {
                return Ok(value);
            }
        }
    }

    fn primary(&mut self) -> Result<Expr, KqlError> {
        match self.next()? {
            Token::Text(text) => Ok(Expr::Literal(Value::String(text))),
            Token::Int(number) => Ok(Expr::Literal(number.into())),
            Token::Real(number) => Ok(Expr::Literal(number.into())),
            Token::Span(seconds) => Ok(Expr::Span(seconds)),
            Token::Mark("(") => {
                let inner = self.expr()?;
                self.expect(")")?;
                Ok(inner)
            }
            Token::Ident(name) => match name.as_str() {
                "true" => Ok(Expr::Literal(true.into())),
                "false" => Ok(Expr::Literal(false.into())),
                "dynamic" => {
                    self.expect("(")?;
                    let value = self.json()?;
                    self.expect(")")?;
                    Ok(Expr::Literal(value))
                }
                _ if self.takes("(") => Ok(Expr::Call(name, self.arguments()?)),
                _ => Ok(Expr::Column(name)),
            },
            other => Err(KqlError::Syntax(format!("unexpected {other:?}"))),
        }
    }

    /// Everything up to the closing bracket of a call or a list.
    fn arguments(&mut self) -> Result<Vec<Expr>, KqlError> {
        let mut found = Vec::new();
        if self.takes(")") {
            return Ok(found);
        }
        loop {
            found.push(self.expr()?);
            if !self.takes(",") {
                self.expect(")")?;
                return Ok(found);
            }
        }
    }

    /// The literal inside `dynamic(...)`.
    fn json(&mut self) -> Result<Value, KqlError> {
        match self.next()? {
            Token::Text(text) => Ok(Value::String(text)),
            Token::Int(number) => Ok(number.into()),
            Token::Real(number) => Ok(number.into()),
            Token::Ident(word) => match word.as_str() {
                "null" => Ok(Value::Null),
                "true" => Ok(true.into()),
                "false" => Ok(false.into()),
                other => Err(KqlError::Syntax(format!("`{other}` in a literal"))),
            },
            Token::Mark("[") => {
                let mut items = Vec::new();
                while !self.takes("]") {
                    items.push(self.json()?);
                    self.takes(",");
                }
                Ok(Value::Array(items))
            }
            Token::Mark("{") => {
                let mut bag = Map::new();
                while !self.takes("}") {
                    let Token::Text(key) = self.next()? else {
                        return Err(KqlError::Syntax("a bag key must be quoted".to_owned()));
                    };
                    self.expect(":")?;
                    bag.insert(key, self.json()?);
                    self.takes(",");
                }
                Ok(Value::Object(bag))
            }
            other => Err(KqlError::Syntax(format!("unexpected {other:?}"))),
        }
    }
}
