//! Ephemeral MathText box composition. Font resolution stays with TextService.
//!
//! Coordinates are baseline-relative, positive upward; rounding occurs only
//! when publishing the root vector product. No box cache or font owner lives here.

/// Geometric allocation or arithmetic failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxError {
    /// A vector allocation exceeded the available memory.
    Allocation,
    /// A dimension or input parameter is not finite.
    NonFinite,
}

/// A resource-agnostic glyph placed inside a mathematical box.
#[derive(Debug, Clone, PartialEq)]
pub struct BoxGlyph<G> {
    /// Resource identity supplied by the shared font authority.
    pub resource: G,
    /// Origin relative to the box baseline.
    pub origin: [f64; 2],
    /// Scale relative to the resource's originally measured point size.
    pub scale: f64,
}

/// Rule rectangle in upward-Y coordinates: left, bottom, width, height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuleRect(pub [f64; 4]);

/// Unrounded mathematical dimensions and resources.
#[derive(Debug, Clone, PartialEq)]
pub struct MathBox<G> {
    /// Horizontal advance, independent of ink overhang.
    pub width: f64,
    /// Height above the baseline.
    pub height: f64,
    /// Depth below the baseline; may be negative for raised content.
    pub depth: f64,
    /// Glyph resources in source order.
    pub glyphs: Vec<BoxGlyph<G>>,
    /// Rules in source order.
    pub rules: Vec<RuleRect>,
}

/// Text-style fraction policy from the declared MathText font family.
#[derive(Debug, Clone, Copy)]
pub struct FractionPolicy {
    /// Rule thickness at the parent size.
    pub thickness: f64,
    /// Mathematical axis above the baseline.
    pub axis: f64,
    /// Parent x-height.
    pub x_height: f64,
    /// Numerator shift in shrunken x-height units.
    pub numerator: f64,
    /// Denominator shift in shrunken x-height units.
    pub denominator: f64,
}

impl<G> MathBox<G> {
    pub(crate) fn finite(&self) -> bool {
        [self.width, self.height, self.depth]
            .iter()
            .all(|v| v.is_finite())
    }

    pub(crate) fn scale(&mut self, scale: f64) {
        self.width *= scale;
        self.height *= scale;
        self.depth *= scale;
        for glyph in &mut self.glyphs {
            glyph.origin[0] *= scale;
            glyph.origin[1] *= scale;
            glyph.scale *= scale;
        }
        for RuleRect(rect) in &mut self.rules {
            for value in rect {
                *value *= scale;
            }
        }
    }

    pub(crate) fn translate(&mut self, x: f64, y: f64) {
        for glyph in &mut self.glyphs {
            glyph.origin[0] += x;
            glyph.origin[1] += y;
        }
        for RuleRect(rect) in &mut self.rules {
            rect[0] += x;
            rect[1] += y;
        }
    }

    /// Empty row or explicit horizontal spacing.
    pub fn empty(width: f64) -> Self {
        Self {
            width,
            height: 0.,
            depth: 0.,
            glyphs: Vec::new(),
            rules: Vec::new(),
        }
    }

    /// Append a child box, preserving source order and unrounded dimensions.
    pub fn append(&mut self, mut child: Self) -> Result<(), BoxError> {
        if !self.finite() || !child.finite() {
            return Err(BoxError::NonFinite);
        }
        self.glyphs
            .try_reserve(child.glyphs.len())
            .map_err(|_| BoxError::Allocation)?;
        self.rules
            .try_reserve(child.rules.len())
            .map_err(|_| BoxError::Allocation)?;
        child.translate(self.width, 0.);
        self.width += child.width;
        self.height = self.height.max(child.height);
        self.depth = self.depth.max(child.depth);
        self.glyphs.extend(child.glyphs);
        self.rules.extend(child.rules);
        if !self.finite() {
            return Err(BoxError::NonFinite);
        }
        Ok(())
    }

    /// Numeric superscript using the declared family's existing metric policy.
    pub fn superscript(
        mut self,
        mut script: Self,
        x_height: f64,
        sup1: f64,
        delta: f64,
        script_space: f64,
    ) -> Result<Self, BoxError> {
        if !self.finite()
            || !script.finite()
            || ![x_height, sup1, delta, script_space]
                .iter()
                .all(|v| v.is_finite())
        {
            return Err(BoxError::NonFinite);
        }
        let rise = (sup1 * x_height).max(script.depth * 0.7 + x_height / 4.);
        script.scale(0.7);
        self.glyphs
            .try_reserve(script.glyphs.len())
            .map_err(|_| BoxError::Allocation)?;
        self.rules
            .try_reserve(script.rules.len())
            .map_err(|_| BoxError::Allocation)?;
        script.translate(self.width + delta * x_height * 0.7, rise);
        self.width += delta * x_height * 0.7 + script.width + script_space * x_height;
        self.height = self.height.max(script.height + rise);
        self.depth = self.depth.max(script.depth - rise);
        self.glyphs.extend(script.glyphs);
        self.rules.extend(script.rules);
        if !self.finite() {
            return Err(BoxError::NonFinite);
        }
        Ok(self)
    }

    /// Compose a text-style fraction with the upstream 0.7 script shrink.
    pub fn fraction(
        mut numerator: Self,
        mut denominator: Self,
        policy: FractionPolicy,
    ) -> Result<Self, BoxError> {
        let FractionPolicy {
            thickness,
            axis,
            x_height,
            numerator: num_shift,
            denominator: den_shift,
        } = policy;
        if !numerator.finite()
            || !denominator.finite()
            || ![thickness, axis, x_height, num_shift, den_shift]
                .iter()
                .all(|v| v.is_finite())
        {
            return Err(BoxError::NonFinite);
        }
        numerator.scale(0.7);
        denominator.scale(0.7);
        let width = numerator.width.max(denominator.width);
        let half_rule = thickness / 2.;
        let num_clearance =
            (num_shift * x_height * 0.7 - numerator.depth - axis - half_rule).max(thickness);
        let den_clearance =
            (axis - half_rule - denominator.height + den_shift * x_height * 0.7).max(thickness);
        let numerator_y = axis + half_rule + num_clearance + numerator.depth;
        let denominator_y = axis - half_rule - den_clearance - denominator.height;
        let height = numerator.height + numerator_y;
        let depth = denominator.depth - denominator_y;
        numerator.translate(
            thickness
                + ((width - numerator.width) / 2.)
                    .clamp(-1e9, 1e9)
                    .round_ties_even(),
            numerator_y,
        );
        denominator.translate(
            thickness
                + ((width - denominator.width) / 2.)
                    .clamp(-1e9, 1e9)
                    .round_ties_even(),
            denominator_y,
        );
        numerator
            .glyphs
            .try_reserve(denominator.glyphs.len())
            .map_err(|_| BoxError::Allocation)?;
        numerator.glyphs.extend(denominator.glyphs);
        numerator
            .rules
            .try_reserve(
                denominator
                    .rules
                    .len()
                    .checked_add(1)
                    .ok_or(BoxError::Allocation)?,
            )
            .map_err(|_| BoxError::Allocation)?;
        numerator
            .rules
            .push(RuleRect([thickness, axis - half_rule, width, thickness]));
        numerator.rules.extend(denominator.rules);
        let result = Self {
            width: width + 2. * thickness,
            height,
            depth,
            glyphs: numerator.glyphs,
            rules: numerator.rules,
        };
        if !result.finite() {
            return Err(BoxError::NonFinite);
        }
        Ok(result)
    }

    /// Compose an overline using upstream rule/glue dimensions.
    pub fn overline(mut self, thickness: f64, physical_size: f64) -> Result<Self, BoxError> {
        if !self.finite() || !thickness.is_finite() || !physical_size.is_finite() {
            return Err(BoxError::NonFinite);
        }
        let glue = 2. * thickness + physical_size * 0.06;
        // The shipped Vlist rounds stretchable glue to integral pixels. Its
        // mathematical height stays unrounded, so move only the body product.
        self.translate(0., glue - glue.clamp(-1e9, 1e9).round_ties_even());
        self.height += 3. * thickness + physical_size * 0.06;
        self.rules
            .try_reserve(1)
            .map_err(|_| BoxError::Allocation)?;
        self.rules.insert(
            0,
            RuleRect([0., self.height - thickness, self.width, thickness]),
        );
        if !self.finite() {
            return Err(BoxError::NonFinite);
        }
        Ok(self)
    }

    /// Publish vector dimensions and shift glyphs/rules by the ceiled top.
    pub fn finish(mut self) -> Result<Self, BoxError> {
        if !self.finite() {
            return Err(BoxError::NonFinite);
        }
        let top = self.height.ceil();
        self.translate(0., top - self.height);
        self.width = self.width.ceil();
        self.height = top;
        self.depth = self.depth.ceil();
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digit(code: char, height: f64) -> MathBox<char> {
        MathBox {
            width: 6.3623046875,
            height,
            depth: 0.,
            glyphs: vec![BoxGlyph {
                resource: code,
                origin: [0., 0.],
                scale: 1.,
            }],
            rules: vec![],
        }
    }

    #[test]
    fn fraction_matches_independent_matplotlib_3112_vector() {
        // DejaVuSans, 10pt, 72dpi. Inputs are full-size unhinted glyph metrics;
        // expected output is the independent official MathText vector product.
        let result = MathBox::fraction(
            digit('1', 7.296875),
            digit('2', 7.421875),
            FractionPolicy {
                thickness: 0.625,
                axis: 2.5,
                x_height: 5.46875,
                numerator: 0.7753142857142857,
                denominator: 0.6857142857142857,
            },
        )
        .expect("fraction")
        .finish()
        .expect("vector");
        assert_eq!([result.width, result.height, result.depth], [6., 9., 4.]);
        for (actual, expected) in result
            .glyphs
            .iter()
            .zip([[0.625, 3.8921875], [0.625, -3.178125]])
        {
            assert!((actual.origin[0] - expected[0]).abs() < 1e-12);
            assert!((actual.origin[1] - expected[1]).abs() < 1e-12);
            assert_eq!(actual.scale, 0.7);
        }
        let expected = [0.625, 2.6421875, 4.45361328125, 0.625];
        for (actual, expected) in result.rules[0].0.into_iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-12);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/fixtures/scientific-extended-oracle/fractions.rs"]
mod fraction_oracle;

#[cfg(test)]
mod family_tests {
    use super::*;
    #[test]
    fn fraction_families_match_official_vector_geometry() {
        for (index, &(inputs, policy, dimensions, origins, rect)) in
            fraction_oracle::CASES.iter().enumerate()
        {
            let make = |m: [f64; 3]| MathBox {
                width: m[0],
                height: m[1],
                depth: m[2],
                glyphs: vec![BoxGlyph {
                    resource: (),
                    origin: [0., 0.],
                    scale: 1.,
                }],
                rules: vec![],
            };
            let result = MathBox::fraction(
                make(inputs[0]),
                make(inputs[1]),
                FractionPolicy {
                    thickness: policy[0],
                    axis: policy[1],
                    x_height: policy[2],
                    numerator: policy[3],
                    denominator: policy[4],
                },
            )
            .expect("fraction")
            .finish()
            .expect("vector");
            assert_eq!(
                [result.width, result.height, result.depth],
                dimensions,
                "case {index}"
            );
            for (glyph, expected) in result.glyphs.iter().zip(origins) {
                for (actual, expected) in glyph.origin.into_iter().zip(expected) {
                    assert!(
                        (actual - expected).abs() < 2e-12,
                        "case {index}: {actual} != {expected}"
                    );
                }
            }
            for (actual, expected) in result.rules[0].0.into_iter().zip(rect) {
                assert!(
                    (actual - expected).abs() < 2e-12,
                    "case {index}: {actual} != {expected}"
                );
            }
        }
    }
}
