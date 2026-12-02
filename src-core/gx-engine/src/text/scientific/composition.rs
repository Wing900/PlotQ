//! Font-independent evaluation of restricted mathematical syntax.
use super::boxes::{BoxError, FractionPolicy, MathBox};
use super::syntax::{Expression, FontRole, Node};

/// Math font constants resolved once for a segment's style.
#[derive(Debug, Clone, Copy)]
pub struct Policy {
    pub quad: f64,
    pub x_height: f64,
    pub sup1: f64,
    pub delta: f64,
    pub script_space: f64,
    pub physical_size: f64,
    pub fraction: FractionPolicy,
}

/// Native resource resolver. Implementations borrow the shared TextService.
pub trait Resources {
    type Glyph;
    type Error: From<BoxError>;
    fn glyph(
        &mut self,
        role: FontRole,
        character: char,
        command: Option<&'static str>,
    ) -> Result<MathBox<Self::Glyph>, Self::Error>;
    fn kern(&mut self, left: &Self::Glyph, right: &Self::Glyph) -> Result<f64, Self::Error>;
}

fn reserve<T>(vec: &mut Vec<T>, count: usize) -> Result<(), BoxError> {
    vec.try_reserve(count).map_err(|_| BoxError::Allocation)
}
fn take<G>(boxes: &mut [Option<MathBox<G>>], index: usize) -> Result<MathBox<G>, BoxError> {
    boxes
        .get_mut(index)
        .and_then(Option::take)
        .ok_or(BoxError::NonFinite)
}

/// Evaluate the arena without recursive traversal or another layout cache.
pub fn compose<R: Resources>(
    expression: &Expression,
    initial_role: FontRole,
    policy: Policy,
    resources: &mut R,
) -> Result<MathBox<R::Glyph>, R::Error> {
    let mut roles = Vec::new();
    reserve(&mut roles, expression.nodes.len())?;
    roles.resize(expression.nodes.len(), initial_role);
    let mut stack = Vec::new();
    reserve(&mut stack, expression.nodes.len())?;
    stack.push((expression.root, initial_role));
    let mut visits = 0usize;
    while let Some((index, role)) = stack.pop() {
        visits = visits.checked_add(1).ok_or(BoxError::Allocation)?;
        if visits > expression.nodes.len() {
            return Err(BoxError::NonFinite.into());
        }
        *roles.get_mut(index).ok_or(BoxError::NonFinite)? = role;
        let value = expression.nodes.get(index).ok_or(BoxError::NonFinite)?;
        match value {
            Node::Row(children) => {
                reserve(&mut stack, children.len())?;
                stack.extend(children.iter().map(|&child| (child, role)));
            }
            Node::Font(role, child) => stack.push((*child, *role)),
            Node::Overline(child) => stack.push((*child, role)),
            Node::Superscript { base, script } => {
                stack.push((*base, role));
                stack.push((*script, role));
            }
            Node::Fraction {
                numerator,
                denominator,
            } => {
                stack.push((*numerator, role));
                stack.push((*denominator, role));
            }
            Node::Character(_) | Node::Symbol { .. } | Node::Space(_) => {}
        }
    }
    let mut boxes = Vec::new();
    reserve(&mut boxes, expression.nodes.len())?;
    boxes.resize_with(expression.nodes.len(), || None);
    for (index, node) in expression.nodes.iter().enumerate() {
        let product = match node {
            Node::Character(character) => resources.glyph(roles[index], *character, None)?,
            Node::Symbol { character, command } => {
                resources.glyph(roles[index], *character, Some(command))?
            }
            Node::Space(width) => MathBox::empty(width * policy.quad),
            Node::Font(_, child) => take(&mut boxes, *child)?,
            Node::Overline(child) => take(&mut boxes, *child)?
                .overline(policy.fraction.thickness, policy.physical_size)?,
            Node::Fraction {
                numerator,
                denominator,
            } => MathBox::fraction(
                take(&mut boxes, *numerator)?,
                take(&mut boxes, *denominator)?,
                policy.fraction,
            )?,
            Node::Superscript { base, script } => take(&mut boxes, *base)?.superscript(
                take(&mut boxes, *script)?,
                policy.x_height,
                policy.sup1,
                policy.delta,
                policy.script_space,
            )?,
            Node::Row(children) => {
                let mut row = MathBox::empty(0.);
                let mut previous_plain = false;
                for (position, &child) in children.iter().enumerate() {
                    let product = take(&mut boxes, child)?;
                    let current = &expression.nodes[child];
                    let character = match current {
                        Node::Character(ch) | Node::Symbol { character: ch, .. } => Some(*ch),
                        _ => None,
                    };
                    let previous = position
                        .checked_sub(1)
                        .map(|p| &expression.nodes[children[p]]);
                    let next = children.get(position + 1).map(|&p| &expression.nodes[p]);
                    let binary = character.is_some_and(|ch| matches!(ch, '+' | '−' | '×' | '⋅'))
                        && position > 0
                        && !matches!(previous, Some(Node::Superscript { .. }));
                    let punctuation = character == Some('.')
                        && !(matches!(previous,Some(Node::Character(ch)) if ch.is_ascii_digit())
                            && matches!(next,Some(Node::Character(ch)) if ch.is_ascii_digit()));
                    if binary {
                        row.width += 0.2 * policy.quad;
                    }
                    let plain = character.is_some() && !binary && !punctuation;
                    if plain
                        && previous_plain
                        && let (Some(left), Some(right)) =
                            (row.glyphs.last(), product.glyphs.first())
                    {
                        row.width += resources.kern(&left.resource, &right.resource)?;
                    }
                    // Decimal points between digits are regular kernable characters.
                    if !product.finite() {
                        return Err(BoxError::NonFinite.into());
                    }
                    row.append(product)?;
                    if binary || punctuation {
                        row.width += 0.2 * policy.quad;
                    }
                    previous_plain = plain;
                }
                row
            }
        };
        boxes[index] = Some(product);
    }
    Ok(take(&mut boxes, expression.root)?)
}
