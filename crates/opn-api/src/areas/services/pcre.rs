//! A small backtracking matcher for the PHP `preg_match` patterns that model
//! XML uses in `<Filters>` (interface and relation option filters). Those
//! patterns lean on negative lookahead (`/^(?!0).*$/`), which the `regex`
//! crate does not offer, so this covers the subset the core models use:
//! literals, `.`, classes, groups, `(?:`, `(?!`, alternation, `* + ?`,
//! anchors, `\d \w \s` and escapes, plus the `i` and `s` flags.

#[derive(Debug, Clone)]
enum Node {
    Char(char),
    Any,
    Class(Vec<ClassItem>, bool),
    Start,
    End,
    Group(Vec<Vec<Node>>),
    NotAhead(Vec<Vec<Node>>),
    Repeat(Box<Node>, usize, usize),
}

#[derive(Debug, Clone)]
enum ClassItem {
    Range(char, char),
    Digit,
    Word,
    Space,
}

pub struct Pattern {
    alternatives: Vec<Vec<Node>>,
    nocase: bool,
    dotall: bool,
}

/// `preg_match($pattern, $subject) === 1`. An unparsable pattern matches everything,
/// so an unsupported filter does not hide options.
pub fn preg_match(pattern: &str, subject: &str) -> bool {
    match Pattern::parse(pattern) {
        Some(compiled) => compiled.find(subject),
        None => true,
    }
}

impl Pattern {
    pub fn parse(pattern: &str) -> Option<Pattern> {
        let delimiter = pattern.chars().next()?;
        let close = if delimiter == '(' { ')' } else { delimiter };
        let end = pattern.rfind(close)?;
        if end == 0 {
            return None;
        }
        let body = &pattern[delimiter.len_utf8()..end];
        let flags = &pattern[end + close.len_utf8()..];
        let mut nocase = flags.contains('i');
        let mut dotall = flags.contains('s');
        let mut chars: Vec<char> = body.chars().collect();
        while chars.len() >= 4 && chars[0] == '(' && chars[1] == '?' {
            let Some(close_at) = chars.iter().position(|ch| *ch == ')') else { break };
            let inner: String = chars[2..close_at].iter().collect();
            if inner.is_empty() || !inner.chars().all(|ch| matches!(ch, 'i' | 's' | 'm' | 'x' | 'u')) {
                break;
            }
            nocase |= inner.contains('i');
            dotall |= inner.contains('s');
            chars.drain(..=close_at);
        }
        let mut parser = Parser { chars, at: 0 };
        let alternatives = parser.alternatives()?;
        if parser.at != parser.chars.len() {
            return None;
        }
        Some(Pattern { alternatives, nocase, dotall })
    }

    pub fn find(&self, subject: &str) -> bool {
        let text: Vec<char> = subject.chars().collect();
        (0..=text.len()).any(|start| self.alts_at(&self.alternatives, &text, start, &mut |_| true))
    }

    fn alts_at(&self, alts: &[Vec<Node>], text: &[char], at: usize, rest: &mut dyn FnMut(usize) -> bool) -> bool {
        alts.iter().any(|seq| self.seq_at(seq, text, at, rest))
    }

    fn seq_at(&self, seq: &[Node], text: &[char], at: usize, rest: &mut dyn FnMut(usize) -> bool) -> bool {
        let Some((first, tail)) = seq.split_first() else {
            return rest(at);
        };
        match first {
            Node::Start => at == 0 && self.seq_at(tail, text, at, rest),
            Node::End => {
                (at == text.len() || (at + 1 == text.len() && text[at] == '\n')) && self.seq_at(tail, text, at, rest)
            }
            Node::NotAhead(alts) => {
                !self.alts_at(alts, text, at, &mut |_| true) && self.seq_at(tail, text, at, rest)
            }
            Node::Group(alts) => self.alts_at(alts, text, at, &mut |next| self.seq_at(tail, text, next, rest)),
            Node::Repeat(node, min, max) => self.repeat((node, *min, *max), 0, tail, text, at, rest),
            atom => match self.atom(atom, text, at) {
                Some(next) => self.seq_at(tail, text, next, rest),
                None => false,
            },
        }
    }

    fn repeat(
        &self,
        (node, min, max): (&Node, usize, usize),
        count: usize,
        tail: &[Node],
        text: &[char],
        at: usize,
        rest: &mut dyn FnMut(usize) -> bool,
    ) -> bool {
        if count < max {
            let one = std::slice::from_ref(node);
            let more = self.seq_at(one, text, at, &mut |next| {
                next != at && self.repeat((node, min, max), count + 1, tail, text, next, rest)
            });
            if more {
                return true;
            }
        }
        count >= min && self.seq_at(tail, text, at, rest)
    }

    fn atom(&self, node: &Node, text: &[char], at: usize) -> Option<usize> {
        let ch = *text.get(at)?;
        let hit = match node {
            Node::Char(want) => {
                if self.nocase {
                    want.to_lowercase().eq(ch.to_lowercase())
                } else {
                    *want == ch
                }
            }
            Node::Any => self.dotall || ch != '\n',
            Node::Class(items, negated) => {
                let inside = items.iter().any(|item| self.class_has(item, ch));
                inside != *negated
            }
            _ => false,
        };
        hit.then_some(at + 1)
    }

    fn class_has(&self, item: &ClassItem, ch: char) -> bool {
        match item {
            ClassItem::Range(low, high) => {
                let within = |c: char| *low <= c && c <= *high;
                within(ch)
                    || (self.nocase && (ch.to_lowercase().any(within) || ch.to_uppercase().any(within)))
            }
            ClassItem::Digit => ch.is_ascii_digit(),
            ClassItem::Word => ch.is_alphanumeric() || ch == '_',
            ClassItem::Space => ch.is_whitespace(),
        }
    }
}

struct Parser {
    chars: Vec<char>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn alternatives(&mut self) -> Option<Vec<Vec<Node>>> {
        let mut alts = vec![self.sequence()?];
        while self.peek() == Some('|') {
            self.at += 1;
            alts.push(self.sequence()?);
        }
        Some(alts)
    }

    fn sequence(&mut self) -> Option<Vec<Node>> {
        let mut seq = Vec::new();
        while let Some(ch) = self.peek() {
            if ch == '|' || ch == ')' {
                break;
            }
            let atom = self.atom()?;
            let atom = self.quantified(atom)?;
            seq.push(atom);
        }
        Some(seq)
    }

    fn quantified(&mut self, atom: Node) -> Option<Node> {
        let (min, max) = match self.peek() {
            Some('*') => (0, usize::MAX),
            Some('+') => (1, usize::MAX),
            Some('?') => (0, 1),
            Some('{') => {
                let close = self.chars[self.at..].iter().position(|ch| *ch == '}')? + self.at;
                let inner: String = self.chars[self.at + 1..close].iter().collect();
                let (low, high) = match inner.split_once(',') {
                    Some((low, "")) => (low.parse().ok()?, usize::MAX),
                    Some((low, high)) => (low.parse().ok()?, high.parse().ok()?),
                    None => {
                        let exact = inner.parse().ok()?;
                        (exact, exact)
                    }
                };
                self.at = close;
                (low, high)
            }
            _ => return Some(atom),
        };
        if matches!(atom, Node::Start | Node::End | Node::NotAhead(_)) {
            return None;
        }
        self.at += 1;
        if matches!(self.peek(), Some('?') | Some('+')) {
            self.at += 1;
        }
        Some(Node::Repeat(Box::new(atom), min, max))
    }

    fn atom(&mut self) -> Option<Node> {
        let ch = self.peek()?;
        self.at += 1;
        Some(match ch {
            '^' => Node::Start,
            '$' => Node::End,
            '.' => Node::Any,
            '(' => {
                let negative = self.chars.get(self.at..self.at + 2) == Some(&['?', '!']);
                let plain = self.chars.get(self.at..self.at + 2) == Some(&['?', ':']);
                if negative || plain {
                    self.at += 2;
                } else if self.peek() == Some('?') {
                    return None;
                }
                let alts = self.alternatives()?;
                if self.peek() != Some(')') {
                    return None;
                }
                self.at += 1;
                if negative {
                    Node::NotAhead(alts)
                } else {
                    Node::Group(alts)
                }
            }
            '[' => self.class()?,
            '\\' => self.escape()?,
            '*' | '+' | '?' | ')' => return None,
            other => Node::Char(other),
        })
    }

    fn escape(&mut self) -> Option<Node> {
        let ch = self.peek()?;
        self.at += 1;
        Some(match ch {
            'd' => Node::Class(vec![ClassItem::Digit], false),
            'D' => Node::Class(vec![ClassItem::Digit], true),
            'w' => Node::Class(vec![ClassItem::Word], false),
            'W' => Node::Class(vec![ClassItem::Word], true),
            's' => Node::Class(vec![ClassItem::Space], false),
            'S' => Node::Class(vec![ClassItem::Space], true),
            'n' => Node::Char('\n'),
            't' => Node::Char('\t'),
            other if other.is_ascii_alphanumeric() => return None,
            other => Node::Char(other),
        })
    }

    fn class(&mut self) -> Option<Node> {
        let mut negated = false;
        if self.peek() == Some('^') {
            negated = true;
            self.at += 1;
        }
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let ch = self.peek()?;
            self.at += 1;
            if ch == ']' && !first {
                break;
            }
            first = false;
            let low = if ch == '\\' {
                let escaped = self.peek()?;
                self.at += 1;
                match escaped {
                    'd' => {
                        items.push(ClassItem::Digit);
                        continue;
                    }
                    'w' => {
                        items.push(ClassItem::Word);
                        continue;
                    }
                    's' => {
                        items.push(ClassItem::Space);
                        continue;
                    }
                    other => other,
                }
            } else {
                ch
            };
            if self.peek() == Some('-') && self.chars.get(self.at + 1).is_some_and(|next| *next != ']') {
                self.at += 1;
                let mut high = self.peek()?;
                self.at += 1;
                if high == '\\' {
                    high = self.peek()?;
                    self.at += 1;
                }
                items.push(ClassItem::Range(low, high));
            } else {
                items.push(ClassItem::Range(low, low));
            }
        }
        Some(Node::Class(items, negated))
    }
}

#[cfg(test)]
mod tests {
    use super::preg_match;

    #[test]
    fn model_filter_patterns_follow_pcre() {
        assert!(preg_match("/^(?!0).*$/", "1"));
        assert!(!preg_match("/^(?!0).*$/", "0"));
        assert!(preg_match("/^(?!0).*$/", ""));
        assert!(!preg_match("/^(?!lo0$).*/", "lo0"));
        assert!(preg_match("/^(?!lo0$).*/", "lo01"));
        assert!(preg_match("/(?s)^((?!group).)*$/", "vlan"));
        assert!(!preg_match("/(?s)^((?!group).)*$/", "a group b"));
        assert!(!preg_match("/^((?!dhcp).)*$/", "dhcp"));
        assert!(preg_match("/^((?!dhcp).)*$/", "192.0.2.1"));
        assert!(preg_match("/1/", "1"));
        assert!(!preg_match("/1/", "0"));
        assert!(preg_match("/^[Ee]xternal.*/", "External rule"));
        assert!(!preg_match("/^[Ee]xternal.*/", "internal"));
        assert!(!preg_match("/^(?!bogons$|bogonsv6$|virusprot$|sshlockout$|__.*).*/", "__wan_network"));
        assert!(!preg_match("/^(?!bogons$|bogonsv6$|virusprot$|sshlockout$|__.*).*/", "bogons"));
        assert!(preg_match("/^(?!bogons$|bogonsv6$|virusprot$|sshlockout$|__.*).*/", "bogonsx"));
        assert!(preg_match("/^abc$/i", "ABC"));
        assert!(preg_match("/^a{2,3}$/", "aaa"));
        assert!(!preg_match("/^a{2,3}$/", "aaaa"));
        assert!(preg_match("/^[a-z0-9\\-]+$/", "a-9"));
    }
}
