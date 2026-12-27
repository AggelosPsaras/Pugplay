//! Minimal reader for Valve's text format (.vdf and .acf files).

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Text(String),
    Map(Vec<(String, Node)>),
}

impl Node {
    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Map(m) => m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn at(&self, path: &[&str]) -> Option<&Node> {
        path.iter().try_fold(self, |n, k| n.get(k))
    }
    pub fn text(&self) -> Option<&str> {
        match self {
            Node::Text(s) => Some(s),
            _ => None,
        }
    }
    pub fn entries(&self) -> &[(String, Node)] {
        match self {
            Node::Map(m) => m,
            _ => &[],
        }
    }
}

enum Tok {
    Str(String),
    Open,
    Close,
}

fn tokens(src: &str) -> Vec<Tok> {
    let mut out = vec![];
    let mut it = src.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '{' => out.push(Tok::Open),
            '}' => out.push(Tok::Close),
            '"' => {
                let mut s = String::new();
                while let Some(c) = it.next() {
                    match c {
                        '"' => break,
                        '\\' => match it.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(o) => s.push(o),
                            None => break,
                        },
                        _ => s.push(c),
                    }
                }
                out.push(Tok::Str(s));
            }
            '/' if it.peek() == Some(&'/') => {
                for c in it.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

pub fn parse(src: &str) -> Node {
    // An explicit stack, so a damaged file can't overflow ours.
    let mut stack: Vec<(String, Vec<(String, Node)>)> = vec![(String::new(), vec![])];
    let mut key: Option<String> = None;
    for t in tokens(src) {
        match t {
            Tok::Str(s) => match key.take() {
                None => key = Some(s),
                Some(k) => stack.last_mut().unwrap().1.push((k, Node::Text(s))),
            },
            Tok::Open => stack.push((key.take().unwrap_or_default(), vec![])),
            Tok::Close => {
                key = None;
                if stack.len() > 1 {
                    let (k, m) = stack.pop().unwrap();
                    stack.last_mut().unwrap().1.push((k, Node::Map(m)));
                }
            }
        }
    }
    while stack.len() > 1 {
        let (k, m) = stack.pop().unwrap();
        stack.last_mut().unwrap().1.push((k, Node::Map(m)));
    }
    Node::Map(stack.pop().unwrap().1)
}
