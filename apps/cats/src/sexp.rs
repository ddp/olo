//! The ledgers' notation: one s-expression a line, of lists, strings and
//! bare words (names and numbers), as Cyberspace's `cats` writes them.

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    List(Vec<Value>),
    Text(String),
    Word(String),
}

impl Value {
    pub fn list(&self) -> Option<&[Value]> {
        match self {
            Value::List(l) => Some(l),
            _ => None,
        }
    }

    /// A string's text or a bare word's.
    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(s) | Value::Word(s) => Some(s),
            Value::List(_) => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Word(s) => s.parse().ok(),
            _ => None,
        }
    }

    /// Its first element's word, if it is a list that begins with one.
    pub fn head(&self) -> Option<&str> {
        match self.list()?.first()? {
            Value::Word(s) => Some(s),
            _ => None,
        }
    }

    /// The first list among `items` headed `name`: a record's field,
    /// `(name value ...)`.
    pub fn field<'a>(items: &'a [Value], name: &str) -> Option<&'a [Value]> {
        items.iter().find(|v| v.head() == Some(name)).and_then(Value::list)
    }
}

/// The one expression `line` holds, or `None` where it is not one whole
/// expression (a torn or empty line: the ledger's reader skips those too).
pub fn parse(line: &str) -> Option<Value> {
    let chars: Vec<char> = line.chars().collect();
    let mut at = 0;
    let value = read(&chars, &mut at, 0)?;
    skip(&chars, &mut at);
    (at == chars.len()).then_some(value)
}

fn skip(c: &[char], at: &mut usize) {
    while *at < c.len() && c[*at].is_whitespace() {
        *at += 1;
    }
}

fn read(c: &[char], at: &mut usize, depth: usize) -> Option<Value> {
    skip(c, at);
    if depth > 64 {
        return None;
    }
    match *c.get(*at)? {
        '(' => {
            *at += 1;
            let mut items = Vec::new();
            loop {
                skip(c, at);
                if *c.get(*at)? == ')' {
                    *at += 1;
                    return Some(Value::List(items));
                }
                items.push(read(c, at, depth + 1)?);
            }
        }
        ')' => None,
        '"' => {
            *at += 1;
            let mut s = String::new();
            loop {
                match *c.get(*at)? {
                    '"' => {
                        *at += 1;
                        return Some(Value::Text(s));
                    }
                    '\\' => {
                        *at += 1;
                        s.push(match *c.get(*at)? {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        });
                    }
                    other => s.push(other),
                }
                *at += 1;
            }
        }
        _ => {
            let start = *at;
            while *at < c.len() && !c[*at].is_whitespace() && c[*at] != '(' && c[*at] != ')' && c[*at] != '"' {
                *at += 1;
            }
            Some(Value::Word(c[start..*at].iter().collect()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_reads_as_written() {
        let v = parse(r#"(turn nandi 798 end_turn 1 "a \"quoted\" task" (usage (turn (input 12) (cost-usd 2.5))))"#).unwrap();
        let l = v.list().unwrap();
        assert_eq!(v.head(), Some("turn"));
        assert_eq!(l[2].number(), Some(798.0));
        assert_eq!(l[5].text(), Some("a \"quoted\" task"));
        let usage = Value::field(l, "usage").unwrap();
        let turn = Value::field(usage, "turn").unwrap();
        assert_eq!(Value::field(turn, "cost-usd").unwrap()[1].number(), Some(2.5));
    }

    #[test]
    fn a_torn_line_is_no_record() {
        assert_eq!(parse("(turn nandi 798"), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("(a) (b)"), None);
        assert_eq!(parse("(a \"unclosed)"), None);
    }
}
