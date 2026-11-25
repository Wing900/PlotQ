//! Dependency-free C10 contract experiment; not a product API.

#[derive(Clone, Copy, Debug, PartialEq)]
struct Target {
    id: u64,
    revision: u64,
    xyz: [f64; 3],
}
#[derive(Clone, Copy, Debug)]
struct Proposal {
    request: u64,
    target: Target,
    proposed: [f64; 3],
}
enum Reply {
    Accept([f64; 3]),
    Reject,
}
#[derive(Debug, PartialEq)]
enum Outcome {
    Accepted,
    Rejected,
    Stale,
    Deleted,
    Ignored,
    Invalid,
}
enum State {
    Idle,
    Dragging(Proposal),
    Pending(Proposal),
}
impl Default for State {
    fn default() -> Self {
        Self::Idle
    }
}
#[derive(Default)]
struct Editor {
    state: State,
    last_request: u64,
}

impl Editor {
    fn begin(&mut self, target: Target) -> bool {
        if !matches!(self.state, State::Idle) || !target.xyz.iter().all(|v| v.is_finite()) {
            return false;
        }
        let Some(request) = self.last_request.checked_add(1) else {
            return false;
        };
        self.last_request = request;
        self.state = State::Dragging(Proposal {
            request,
            target,
            proposed: target.xyz,
        });
        true
    }
    fn motion(&mut self, xyz: [f64; 3]) -> bool {
        if !xyz.iter().all(|v| v.is_finite()) {
            return false;
        }
        if let State::Dragging(p) = &mut self.state {
            p.proposed = xyz;
            true
        } else {
            false
        }
    }
    fn preview(&self) -> Option<[f64; 3]> {
        match self.state {
            State::Idle => None,
            State::Dragging(p) | State::Pending(p) => Some(p.proposed),
        }
    }
    fn release(&mut self) -> Option<Proposal> {
        if let State::Dragging(p) = self.state {
            self.state = State::Pending(p);
            Some(p)
        } else {
            None
        }
    }
    fn cancel(&mut self) {
        self.state = State::Idle;
    }
    // In this harness the owner is supplied explicitly; production Python routing
    // will return an authoritative snapshot rather than mutating a NumPy array here.
    fn resolve(&mut self, request: u64, owner: Option<&mut Target>, reply: Reply) -> Outcome {
        let State::Pending(p) = self.state else {
            return Outcome::Ignored;
        };
        if request != p.request {
            return Outcome::Ignored;
        }
        self.state = State::Idle;
        let Some(owner) = owner.filter(|o| o.id == p.target.id) else {
            return Outcome::Deleted;
        };
        if owner.revision != p.target.revision {
            return Outcome::Stale;
        }
        match reply {
            Reply::Reject => Outcome::Rejected,
            Reply::Accept(xyz) => {
                if !xyz.iter().all(|v| v.is_finite()) {
                    return Outcome::Invalid;
                }
                let Some(revision) = owner.revision.checked_add(1) else {
                    return Outcome::Invalid;
                };
                owner.xyz = xyz;
                owner.revision = revision;
                Outcome::Accepted
            }
        }
    }
}

struct Candidates {
    ids: Vec<u64>,
    cursor: usize,
}
impl Candidates {
    // Input is already hit-filtered, in actual back-to-front draw order.
    // This tests selection policy only, not geometric intersection or projection.
    fn new(back_to_front: &[u64]) -> Self {
        let mut ids = Vec::new();
        for &id in back_to_front.iter().rev() {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        Self { ids, cursor: 0 }
    }
    fn selected(&self) -> Option<u64> {
        self.ids.get(self.cursor).copied()
    }
    fn cycle(&mut self) -> Option<u64> {
        if self.ids.is_empty() {
            return None;
        }
        self.cursor = (self.cursor + 1) % self.ids.len();
        self.selected()
    }
}

fn main() {
    let mut owner = Target {
        id: 41,
        revision: 7,
        xyz: [0., 1., 2.],
    };
    let mut editor = Editor::default();
    let mut candidates = Candidates::new(&[41, 42]);
    println!(
        "T2: top {:?}, next {:?}",
        candidates.selected(),
        candidates.cycle()
    );
    assert!(editor.begin(owner));
    assert!(editor.motion([3., 4., 5.]));
    println!("T7: preview {:?}; owner {:?}", editor.preview(), owner);
    let p = editor.release().unwrap();
    println!(
        "T7: corrected confirmation {:?}",
        editor.resolve(p.request, Some(&mut owner), Reply::Accept([3., 0., 5.]))
    );
    println!("T7: owner {:?}", owner);
    assert!(editor.begin(owner));
    editor.motion([99.; 3]);
    let p = editor.release().unwrap();
    println!(
        "T7: rejection {:?}",
        editor.resolve(p.request, Some(&mut owner), Reply::Reject)
    );
    editor.cancel();
    println!("Protocol replay complete; GUI/GPU/local-upload performance not measured.");
}

#[cfg(test)]
mod tests {
    use super::*;
    fn target() -> Target {
        Target {
            id: 41,
            revision: 7,
            xyz: [0., 1., 2.],
        }
    }
    fn pending(e: &mut Editor, t: Target) -> Proposal {
        assert!(e.begin(t));
        assert!(e.motion([3., 4., 5.]));
        e.release().unwrap()
    }
    #[test]
    fn preview_and_release_do_not_mutate_owner() {
        let t = target();
        let mut e = Editor::default();
        let p = pending(&mut e, t);
        assert_eq!(t.xyz, [0., 1., 2.]);
        assert_eq!(p.proposed, [3., 4., 5.]);
        assert_eq!(e.preview(), Some(p.proposed));
        assert!(!e.begin(t));
        assert!(!e.motion([9.; 3]));
        assert!(e.release().is_none());
    }
    #[test]
    fn owner_can_correct_coordinate() {
        let mut t = target();
        let mut e = Editor::default();
        let p = pending(&mut e, t);
        assert_eq!(
            e.resolve(p.request, Some(&mut t), Reply::Accept([3., 0., 5.])),
            Outcome::Accepted
        );
        assert_eq!(t.xyz, [3., 0., 5.]);
        assert_eq!(t.revision, 8);
        assert_eq!(e.preview(), None);
    }
    #[test]
    fn rejection_keeps_owner() {
        let mut t = target();
        let old = t;
        let mut e = Editor::default();
        let p = pending(&mut e, t);
        assert_eq!(
            e.resolve(p.request, Some(&mut t), Reply::Reject),
            Outcome::Rejected
        );
        assert_eq!(t, old);
        assert_eq!(e.preview(), None);
    }
    #[test]
    fn stale_owner_wins() {
        let mut t = target();
        let mut e = Editor::default();
        let p = pending(&mut e, t);
        t.revision += 1;
        t.xyz = [8.; 3];
        assert_eq!(
            e.resolve(p.request, Some(&mut t), Reply::Accept(p.proposed)),
            Outcome::Stale
        );
        assert_eq!(t.xyz, [8.; 3]);
        assert_eq!(e.preview(), None);
    }
    #[test]
    fn deleted_or_replaced_target_cannot_be_edited() {
        let mut e = Editor::default();
        let p = pending(&mut e, target());
        assert_eq!(
            e.resolve(p.request, None, Reply::Accept(p.proposed)),
            Outcome::Deleted
        );
        let mut replacement = Target { id: 42, ..target() };
        let p = pending(&mut e, target());
        assert_eq!(
            e.resolve(p.request, Some(&mut replacement), Reply::Accept(p.proposed)),
            Outcome::Deleted
        );
        assert_eq!(replacement.xyz, target().xyz);
    }
    #[test]
    fn cancelled_reply_cannot_end_newer_request() {
        let mut t = target();
        let mut e = Editor::default();
        let old = pending(&mut e, t);
        e.cancel();
        let new = pending(&mut e, t);
        assert_ne!(new.request, old.request);
        assert_eq!(
            e.resolve(old.request, Some(&mut t), Reply::Accept([99.; 3])),
            Outcome::Ignored
        );
        assert_eq!(e.preview(), Some(new.proposed));
        assert_eq!(t.xyz, target().xyz);
        assert_eq!(
            e.resolve(new.request, Some(&mut t), Reply::Accept(new.proposed)),
            Outcome::Accepted
        );
    }
    #[test]
    fn unknown_reply_during_drag_preserves_capture() {
        let mut e = Editor::default();
        let mut t = target();
        assert!(e.begin(t));
        assert_eq!(
            e.resolve(900, Some(&mut t), Reply::Reject),
            Outcome::Ignored
        );
        assert!(e.motion([1.; 3]));
        assert!(e.release().is_some());
    }
    #[test]
    fn nonfinite_values_cannot_reach_owner() {
        let mut e = Editor::default();
        let mut t = target();
        assert!(!e.begin(Target {
            xyz: [f64::NAN; 3],
            ..t
        }));
        assert!(e.begin(t));
        assert!(!e.motion([f64::INFINITY; 3]));
        assert_eq!(e.preview(), Some(t.xyz));
        let p = e.release().unwrap();
        assert_eq!(
            e.resolve(p.request, Some(&mut t), Reply::Accept([f64::NAN; 3])),
            Outcome::Invalid
        );
        assert_eq!(t, target());
        assert_eq!(e.preview(), None);
    }
    #[test]
    fn revision_exhaustion_does_not_mutate_owner() {
        let mut t = Target {
            revision: u64::MAX,
            ..target()
        };
        let mut e = Editor::default();
        let p = pending(&mut e, t);
        assert_eq!(
            e.resolve(p.request, Some(&mut t), Reply::Accept(p.proposed)),
            Outcome::Invalid
        );
        assert_eq!(t.xyz, target().xyz);
    }
    #[test]
    fn cancellation_leaves_authority_untouched() {
        let t = target();
        let mut e = Editor::default();
        assert!(e.begin(t));
        e.motion([9.; 3]);
        e.cancel();
        assert_eq!(e.preview(), None);
        assert!(e.release().is_none());
        assert_eq!(t, target());
    }
    #[test]
    fn painter_candidates_keep_ids_across_reorder() {
        let mut c = Candidates::new(&[41, 42, 43]);
        assert_eq!(c.selected(), Some(43));
        assert_eq!(c.cycle(), Some(42));
        assert_eq!(c.cycle(), Some(41));
        assert_eq!(c.cycle(), Some(43));
        let changed = Candidates::new(&[43, 41, 42]);
        assert_eq!(changed.selected(), Some(42));
        // These are stable data IDs, never the draw-order slot (0,1,2).
        assert_eq!(c.ids, vec![43, 42, 41]);
    }
    #[test]
    fn empty_and_duplicate_candidates_are_safe() {
        let mut c = Candidates::new(&[]);
        assert_eq!(c.cycle(), None);
        assert_eq!(c.selected(), None);
        let mut c = Candidates::new(&[41, 42, 41]);
        assert_eq!(c.ids, vec![41, 42]);
        assert_eq!(c.cycle(), Some(42));
    }
}
