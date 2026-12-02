//! Iterative restricted MathText syntax. No Python parser or recursive call stack.

/// Syntax or allocation failure while declaring a mathematical document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxError {
    Unsupported,
    Allocation,
}

/// Declared math font role; resolution belongs to the shared font authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontRole {
    Normal,
    Default,
    Roman,
    Italic,
    Bold,
}

/// One expression in an arena; child indices preserve input order.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Character(char),
    Symbol {
        character: char,
        command: &'static str,
    },
    Space(f64),
    Row(Vec<usize>),
    Font(FontRole, usize),
    Superscript {
        base: usize,
        script: usize,
    },
    Fraction {
        numerator: usize,
        denominator: usize,
    },
    Overline(usize),
}

/// One math segment's syntax tree, without layout state or resources.
#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub nodes: Vec<Node>,
    pub root: usize,
}

#[derive(Debug)]
enum Completion {
    Root,
    Group,
    Font(FontRole),
    Superscript(usize),
    Numerator,
    Denominator(usize),
    Overline,
}
struct Frame {
    children: Vec<usize>,
    completion: Completion,
}

fn push<T>(values: &mut Vec<T>, value: T) -> Result<(), SyntaxError> {
    values.try_reserve(1).map_err(|_| SyntaxError::Allocation)?;
    values.push(value);
    Ok(())
}
fn node(nodes: &mut Vec<Node>, value: Node) -> Result<usize, SyntaxError> {
    let index = nodes.len();
    push(nodes, value)?;
    Ok(index)
}
fn append(frames: &mut [Frame], index: usize) -> Result<(), SyntaxError> {
    let frame = frames.last_mut().ok_or(SyntaxError::Unsupported)?;
    push(&mut frame.children, index)
}
fn open(
    input: &mut std::iter::Peekable<std::str::Chars<'_>>,
    frames: &mut Vec<Frame>,
    completion: Completion,
) -> Result<(), SyntaxError> {
    while input.peek().is_some_and(|c| c.is_whitespace()) {
        input.next();
    }
    if input.next() != Some('{') {
        return Err(SyntaxError::Unsupported);
    }
    push(
        frames,
        Frame {
            children: Vec::new(),
            completion,
        },
    )
}

impl Expression {
    /// Parse a math segment (without its `$` delimiters). Nesting uses a checked
    /// arena and explicit frame vector, so it adds no fixed depth restriction.
    pub fn parse(source: &str) -> Result<Self, SyntaxError> {
        let mut nodes = Vec::new();
        let mut frames = Vec::new();
        push(
            &mut frames,
            Frame {
                children: Vec::new(),
                completion: Completion::Root,
            },
        )?;
        let mut input = source.chars().peekable();
        while let Some(ch) = input.next() {
            if ch.is_whitespace() {
                continue;
            }
            match ch {
                '{' => push(
                    &mut frames,
                    Frame {
                        children: Vec::new(),
                        completion: Completion::Group,
                    },
                )?,
                '}' => {
                    if frames.len() == 1 {
                        return Err(SyntaxError::Unsupported);
                    }
                    let frame = frames.pop().ok_or(SyntaxError::Unsupported)?;
                    let body = node(&mut nodes, Node::Row(frame.children))?;
                    let result = match frame.completion {
                        Completion::Root => return Err(SyntaxError::Unsupported),
                        Completion::Group => body,
                        Completion::Font(role) => node(&mut nodes, Node::Font(role, body))?,
                        Completion::Superscript(base) => {
                            node(&mut nodes, Node::Superscript { base, script: body })?
                        }
                        Completion::Overline => node(&mut nodes, Node::Overline(body))?,
                        Completion::Numerator => {
                            open(&mut input, &mut frames, Completion::Denominator(body))?;
                            continue;
                        }
                        Completion::Denominator(numerator) => node(
                            &mut nodes,
                            Node::Fraction {
                                numerator,
                                denominator: body,
                            },
                        )?,
                    };
                    append(&mut frames, result)?;
                }
                '^' => {
                    let base = frames
                        .last_mut()
                        .and_then(|frame| frame.children.pop())
                        .ok_or(SyntaxError::Unsupported)?;
                    if input.peek() == Some(&'{') {
                        open(&mut input, &mut frames, Completion::Superscript(base))?;
                    } else {
                        let ch = input.next().ok_or(SyntaxError::Unsupported)?;
                        if matches!(ch, '\\' | '$' | '}' | '^' | '_') {
                            return Err(SyntaxError::Unsupported);
                        }
                        let script = node(&mut nodes, Node::Character(ch))?;
                        let index = node(&mut nodes, Node::Superscript { base, script })?;
                        append(&mut frames, index)?;
                    }
                }
                '\\' => {
                    let mut command = String::new();
                    while input.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                        command
                            .try_reserve(1)
                            .map_err(|_| SyntaxError::Allocation)?;
                        command.push(input.next().ok_or(SyntaxError::Unsupported)?);
                    }
                    let value = match command.as_str() {
                        "mathdefault" | "mathregular" => {
                            open(&mut input, &mut frames, Completion::Font(FontRole::Default))?;
                            continue;
                        }
                        "mathrm" => {
                            open(&mut input, &mut frames, Completion::Font(FontRole::Roman))?;
                            continue;
                        }
                        "mathit" => {
                            open(&mut input, &mut frames, Completion::Font(FontRole::Italic))?;
                            continue;
                        }
                        "mathbf" => {
                            open(&mut input, &mut frames, Completion::Font(FontRole::Bold))?;
                            continue;
                        }
                        "frac" => {
                            open(&mut input, &mut frames, Completion::Numerator)?;
                            continue;
                        }
                        "overline" => {
                            open(&mut input, &mut frames, Completion::Overline)?;
                            continue;
                        }
                        "times" => Node::Symbol {
                            character: '×',
                            command: "times",
                        },
                        "cdot" => Node::Symbol {
                            character: '⋅',
                            command: "cdot",
                        },
                        "" => match input.next().ok_or(SyntaxError::Unsupported)? {
                            ',' => Node::Space(0.16667),
                            ';' => Node::Space(0.27778),
                            '!' => Node::Space(-0.16667),
                            ' ' | ':' => Node::Space(0.22222),
                            ch @ ('$' | '%' | '{' | '}' | '_') => Node::Character(ch),
                            _ => return Err(SyntaxError::Unsupported),
                        },
                        _ => return Err(SyntaxError::Unsupported),
                    };
                    let index = node(&mut nodes, value)?;
                    append(&mut frames, index)?;
                }
                '$' | '_' => return Err(SyntaxError::Unsupported),
                other => {
                    let index = node(
                        &mut nodes,
                        Node::Character(if other == '-' { '−' } else { other }),
                    )?;
                    append(&mut frames, index)?;
                }
            }
        }
        if frames.len() != 1 {
            return Err(SyntaxError::Unsupported);
        }
        let root = node(
            &mut nodes,
            Node::Row(frames.pop().ok_or(SyntaxError::Unsupported)?.children),
        )?;
        Ok(Self { nodes, root })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_fraction_overline_and_scripts_preserve_source_tree() {
        let parsed =
            Expression::parse(r"\mathdefault{1-\overline{\frac{1}{2}}+2\cdot10^{-3}}").unwrap();
        assert!(
            parsed
                .nodes
                .iter()
                .any(|n| matches!(n, Node::Fraction { .. }))
        );
        assert!(parsed.nodes.iter().any(|n| matches!(n, Node::Overline(_))));
        assert!(
            parsed
                .nodes
                .iter()
                .any(|n| matches!(n, Node::Superscript { .. }))
        );
        assert!(parsed.nodes.iter().any(|n| matches!(
            n,
            Node::Symbol {
                character: '⋅', ..
            }
        )));
    }
    #[test]
    fn nesting_uses_explicit_frames_and_invalid_syntax_is_rejected() {
        let source = format!("{}1{}", "{".repeat(10000), "}".repeat(10000));
        assert!(Expression::parse(&source).is_ok());
        for source in [r"\frac{1}", r"\unknown{1}", "1}", "{1", "1^", "$1$"] {
            assert_eq!(Expression::parse(source), Err(SyntaxError::Unsupported));
        }
    }
}

/// A borrowed plain or mathematical segment of an Artist string.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span<'a> {
    pub text: &'a str,
    pub math: bool,
}

/// Partition matched, unescaped dollar delimiters without interpreting layout.
pub fn spans(source: &str) -> Result<Vec<Span<'_>>, SyntaxError> {
    let mut result = Vec::new();
    let mut math = false;
    let mut start = 0;
    let mut escaped = false;
    for (index, ch) in source.char_indices() {
        if ch == '$' && !escaped {
            push(
                &mut result,
                Span {
                    text: &source[start..index],
                    math,
                },
            )?;
            math = !math;
            start = index + 1;
        }
        escaped = ch == '\\' && !escaped;
    }
    if math {
        return Err(SyntaxError::Unsupported);
    }
    push(
        &mut result,
        Span {
            text: &source[start..],
            math: false,
        },
    )?;
    Ok(result)
}
