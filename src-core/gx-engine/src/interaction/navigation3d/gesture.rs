use super::{
    AxisConstraint, NavigationError, OrbitRequest, PanRequest, RotationPolicy, orbit, pan,
    scale_limits,
};
use crate::{model::figure::ViewId, solve::scale::Scale};

/// Explicit configurable mouse bindings, evaluated in rotate/pan/zoom priority.
#[derive(Clone, Copy, Debug)]
pub struct MouseBindings<'a> {
    /// Buttons which orbit the camera.
    pub rotate: &'a [u8],
    /// Buttons which pan ranges.
    pub pan: &'a [u8],
    /// Buttons which zoom ranges.
    pub zoom: &'a [u8],
}
impl Default for MouseBindings<'static> {
    fn default() -> Self {
        Self {
            rotate: &[1],
            pan: &[2],
            zoom: &[3],
        }
    }
}

/// Immutable Figure/view state observed by one standard event callback.
pub struct NavigationContext<'a> {
    /// Existing owner/slot/generation identity.
    pub view: ViewId,
    /// Target epoch; changing it cancels a captured gesture.
    pub target_generation: u64,
    /// Whether a valid projection matrix is available to standard interaction.
    pub has_matrix: bool,
    /// Standard navigation mode suppresses the ordinary mouse callback.
    pub toolbar_active: bool,
    /// Current elevation, azimuth and roll in degrees.
    pub angles: [f64; 3],
    /// Current directed ranges.
    pub limits: [[f64; 2]; 3],
    /// Built-in scales for pan/zoom.
    pub scales: [Scale; 3],
    /// Basis of the query matrix currently used for event navigation.
    pub basis: [[f64; 3]; 3],
    /// Normalized box aspect.
    pub box_aspect: [f64; 3],
    /// Current camera distance.
    pub distance: f64,
    /// Standard projected pseudo-width and pseudo-height.
    pub pseudo_size: [f64; 2],
    /// Current rotation policy, including default arcball.
    pub rotation: RotationPolicy,
    /// Current configurable mouse binding declarations.
    pub buttons: MouseBindings<'a>,
}

/// Events are consumed in source sequence order; no move coalescing is applied.
#[derive(Clone, Copy, Debug)]
pub enum GestureEvent {
    /// Standard button callback; outside clicks leave this view's state alone.
    Press {
        /// Monotonic event sequence.
        sequence: u64,
        /// Native hit-test result.
        in_axes: Option<ViewId>,
        /// Full-precision projected event coordinate.
        position: [f64; 2],
        /// Standard button number.
        button: u8,
    },
    /// Standard motion callback, including no-button and outside-view events.
    Motion {
        /// Monotonic event sequence.
        sequence: u64,
        /// Native hit-test result.
        in_axes: Option<ViewId>,
        /// Full-precision projected event coordinate.
        position: Option<[f64; 2]>,
        /// Native inverse of integer event pixels, used by pan.
        pan_position: Option<[f64; 2]>,
        /// Whether the key is exactly Control.
        control: bool,
    },
    /// Release clears the pressed button even outside this Axes.
    Release {
        /// Monotonic event sequence.
        sequence: u64,
    },
    /// Host cancellation on close/focus loss/removal or external invalidation.
    Cancel {
        /// Monotonic event sequence.
        sequence: u64,
    },
}
impl GestureEvent {
    fn sequence(self) -> u64 {
        match self {
            Self::Press { sequence, .. }
            | Self::Motion { sequence, .. }
            | Self::Release { sequence }
            | Self::Cancel { sequence } => sequence,
        }
    }
}

/// Native proposal; facade applies it and dispatches callbacks in explicit order.
#[derive(Clone, Copy, Debug)]
pub enum NavigationProposal {
    /// Standard view_init changes shared angles but resets distance only at source.
    Orbit {
        /// New elevation, azimuth and roll.
        angles: [f64; 3],
        /// New distance of the initiating Axes only.
        source_distance: f64,
        /// Emit the standard sphere ambiguity warning.
        ambiguous: bool,
    },
    /// XYZ limit proposals; shared_range_actions supplies setter/callback order.
    Limits([[f64; 2]; 3]),
}
/// Scheduling and mutation outcome without executing Python callbacks.
#[derive(Clone, Copy, Debug, Default)]
pub struct GestureOutcome {
    /// Native state proposal, if a change callback was performed.
    pub proposal: Option<NavigationProposal>,
    /// The standard callback requests a deferred draw after this transition.
    pub draw_idle: bool,
    /// A target/identity epoch change cancelled capture.
    pub cancelled: bool,
}

/// View-scoped ordered pointer state. Input errors leave it unchanged.
#[derive(Clone, Copy, Debug, Default)]
pub struct GestureState {
    sequence: Option<u64>,
    capture: Option<(ViewId, u64, u8, [f64; 2])>,
}
impl GestureState {
    /// Reconstruct one standard callback's declared event state. The facade
    /// publishes the returned cursor only after the standard setter/callback
    /// sequence succeeds; this introduces no second persistent gesture cache.
    pub fn from_declared_capture(
        view: ViewId,
        target_generation: u64,
        button: Option<u8>,
        previous: [f64; 2],
    ) -> Self {
        Self {
            sequence: None,
            capture: button.map(|button| (view, target_generation, button, previous)),
        }
    }
    /// Button currently captured by this view.
    pub fn button(&self) -> Option<u8> {
        self.capture.map(|(_, _, button, _)| button)
    }
    /// Projected starting point for the next motion transition.
    pub fn previous(&self) -> Option<[f64; 2]> {
        self.capture.map(|(_, _, _, point)| point)
    }
    /// Process one strictly ordered event, preserving outside/missing-coordinate
    /// early returns, zero-orbit movement and deferred-draw semantics.
    pub fn handle(
        &mut self,
        event: GestureEvent,
        context: &NavigationContext<'_>,
    ) -> Result<GestureOutcome, NavigationError> {
        if self.sequence.is_some_and(|last| event.sequence() <= last) {
            return Err(NavigationError::EventOrder);
        }
        if context.view.owner == 0 || context.view.generation == 0 || context.target_generation == 0
        {
            return Err(NavigationError::Parameter("gesture identity"));
        }
        let mut next = *self;
        next.sequence = Some(event.sequence());
        let cancelled = next.capture.is_some_and(|(view, target, _, _)| {
            view != context.view || target != context.target_generation
        });
        if cancelled {
            next.capture = None;
        }
        let mut outcome = next.process(event, context)?;
        outcome.cancelled = cancelled;
        *self = next;
        Ok(outcome)
    }
    fn process(
        &mut self,
        event: GestureEvent,
        c: &NavigationContext<'_>,
    ) -> Result<GestureOutcome, NavigationError> {
        match event {
            GestureEvent::Release { .. } | GestureEvent::Cancel { .. } => {
                self.capture = None;
                Ok(GestureOutcome::default())
            }
            GestureEvent::Press {
                in_axes,
                position,
                button,
                ..
            } => {
                if in_axes == Some(c.view) {
                    if !position.into_iter().all(f64::is_finite) {
                        return Err(NavigationError::Parameter("press position"));
                    }
                    self.capture = Some((c.view, c.target_generation, button, position));
                }
                Ok(GestureOutcome::default())
            }
            GestureEvent::Motion {
                in_axes,
                position,
                pan_position,
                control,
                ..
            } => {
                let Some((view, target, button, previous)) = self.capture else {
                    return Ok(GestureOutcome::default());
                };
                if c.toolbar_active || !c.has_matrix || in_axes != Some(c.view) {
                    return Ok(GestureOutcome::default());
                }
                let Some(current) = position else {
                    return Ok(GestureOutcome::default());
                };
                if !current.into_iter().all(f64::is_finite) {
                    return Err(NavigationError::Parameter("motion position"));
                }
                let proposal = if c.buttons.rotate.contains(&button) {
                    let Some(result) = orbit(OrbitRequest {
                        angles: c.angles,
                        previous,
                        current,
                        pseudo_size: c.pseudo_size,
                        policy: c.rotation,
                        control,
                    })?
                    else {
                        return Ok(GestureOutcome::default());
                    };
                    Some(NavigationProposal::Orbit {
                        angles: result.angles,
                        source_distance: 10.0,
                        ambiguous: result.ambiguous,
                    })
                } else if c.buttons.pan.contains(&button) {
                    let current = pan_position.ok_or(NavigationError::Parameter("pan position"))?;
                    let delta = std::array::from_fn(|i| current[i] - previous[i]);
                    if delta == [0.0; 2] {
                        None
                    } else {
                        Some(NavigationProposal::Limits(pan(PanRequest {
                            limits: c.limits,
                            scales: c.scales,
                            basis: c.basis,
                            box_aspect: c.box_aspect,
                            distance: c.distance,
                            delta,
                            constraint: AxisConstraint::Both,
                        })?))
                    }
                } else if c.buttons.zoom.contains(&button) {
                    let factor = c.pseudo_size[1] / (c.pseudo_size[1] - (current[1] - previous[1]));
                    Some(NavigationProposal::Limits(scale_limits(
                        c.limits,
                        c.scales,
                        [factor; 3],
                    )?))
                } else {
                    None
                };
                self.capture = Some((view, target, button, current));
                Ok(GestureOutcome {
                    proposal,
                    draw_idle: true,
                    cancelled: false,
                })
            }
        }
    }
}
