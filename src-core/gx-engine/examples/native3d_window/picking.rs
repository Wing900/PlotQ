//! Window adapter and simulated asynchronous owner, not a Python data source.
use super::*;
use matplotlib_gx_core::{
    interaction::{
        Candidates, Editor, MotionMailbox, Phase, Proposal, Reply, Resolution, ScreenIndex,
        ScreenPoint, Snapshot, linear_pick,
    },
    model::{PointRef, PointRefKind, PointRefs},
    solve::{
        camera3d::{divide_clip, solve_camera3d},
        scatter3d::DepthOrder,
    },
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    time::Duration,
};
#[cfg(test)]
#[path = "picking_tests.rs"]
mod protocol_tests;

type Xyz = [f64; 3];
type Pixel = [f64; 2];
const DIAMETER: f32 = 22.;
const DELAY: Duration = Duration::from_millis(600);
const REPLY_CAPACITY: usize = 8;
const LINE_ID: u64 = 1;
const fn line_ref(slot: usize) -> PointRef {
    PointRef {
        primitive: LINE_ID,
        kind: PointRefKind::Line3d,
        slot,
    }
}
#[derive(Clone, Copy)]
enum OwnerMode {
    Accept,
    Reject,
    Correct,
}
struct Drag {
    anchor: Xyz,
    press: Pixel,
    basis: [Xyz; 2],
}
struct Scheduled {
    due: Instant,
    proposal: Proposal,
    mode: OwnerMode,
}
#[derive(Clone, PartialEq)]
struct HoverStamp {
    matrix: [[f64; 4]; 4],
    origin: Xyz,
    size: [u32; 2],
    generation: u64,
}
#[derive(Clone, Copy)]
pub(super) enum Picker {
    Scan,
    Tiles(u32),
}
enum Projected {
    Scan(Vec<ScreenPoint>),
    Tiles(ScreenIndex),
}
pub(super) struct Demo {
    owner: Vec<Snapshot>,
    slots: HashMap<u64, usize>,
    retired: HashSet<u64>,
    generation: u64,
    picker: Picker,
    projection: Option<(HoverStamp, Projected)>,
    projection_builds: u64,
    hover_pixel: Option<Pixel>,
    dirty: RefCell<BTreeSet<usize>>,
    overlay: Cell<Option<(Option<u64>, Option<Proposal>)>>,
    refs: PointRefs,
    line_base: [Xyz; 2],
    editor: Editor,
    drag: Option<Drag>,
    motion: MotionMailbox,
    replies: VecDeque<Scheduled>,
    queue_peak: usize,
    queue_rejected: u64,
    mode: OwnerMode,
    candidates: Candidates,
    hover_stamp: Option<HoverStamp>,
    timed_smoke: Option<(Instant, u64)>,
    timed_complete: bool,
    line_shadow: Cell<Option<[Xyz; 2]>>,
    pub(super) status: &'static str,
}
fn dot(a: Xyz, b: Xyz) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn cross(a: Xyz, b: Xyz) -> Xyz {
    std::array::from_fn(|i| a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3])
}
impl Demo {
    #[cfg(test)]
    pub(super) fn new() -> Self {
        Self::with_count(3, Picker::Scan)
    }
    pub(super) fn with_count(count: usize, picker: Picker) -> Self {
        let positions = [[-0.65, -0.25, 0.], [0.65, 0.25, 0.], [0.25, -0.6, 0.4]];
        let mut refs = PointRefs::new(1024);
        refs.replace(41, &[line_ref(0)]).unwrap();
        refs.replace(42, &[line_ref(1)]).unwrap();
        let mut seed = 0x512a_99cd_0103_7231_u64;
        let mut sample = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 32) as f64 / f64::from(u32::MAX) * 1.6 - 0.8
        };
        let owner: Vec<_> = (0..count)
            .map(|i| Snapshot {
                id: if i < 3 {
                    41 + i as u64
                } else {
                    1000 + 3 * i as u64
                },
                revision: 0,
                xyz: positions
                    .get(i)
                    .copied()
                    .unwrap_or_else(|| [sample(), sample(), sample()]),
            })
            .collect();
        let slots = owner.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        Self {
            refs,
            line_base: [positions[0], positions[1]],
            owner,
            slots,
            retired: HashSet::new(),
            generation: 0,
            picker,
            projection: None,
            projection_builds: 0,
            hover_pixel: None,
            dirty: RefCell::default(),
            overlay: Cell::new(None),
            editor: Editor::default(),
            drag: None,
            motion: MotionMailbox::default(),
            replies: VecDeque::with_capacity(REPLY_CAPACITY),
            queue_peak: 0,
            queue_rejected: 0,
            mode: OwnerMode::Accept,
            candidates: Candidates::default(),
            hover_stamp: None,
            timed_smoke: None,
            timed_complete: false,
            line_shadow: Cell::new(None),
            status: "A accept / D reject / C correct; 600 ms owner",
        }
    }
    pub(super) fn camera() -> Camera3dRequest {
        Camera3dRequest {
            limits: [[-2., 2.]; 3],
            box_aspect: [1.; 3],
            zoom: 2.3,
            elev_deg: 26.,
            azim_deg: -65.,
            roll_deg: 0.,
            distance: 10.,
            projection: Projection3d::Orthographic,
        }
    }
    pub(super) fn active(&self) -> bool {
        self.editor.phase() != Phase::Idle
    }
    pub(super) fn dragging(&self) -> bool {
        self.editor.phase() == Phase::Dragging
    }
    pub(super) fn selected(&self) -> Option<u64> {
        self.editor
            .preview()
            .map(|p| p.base.id)
            .or_else(|| self.candidates.selected())
    }
    pub(super) fn mode(&mut self, accept: bool) {
        self.mode = if accept {
            OwnerMode::Accept
        } else {
            OwnerMode::Reject
        };
        self.status = if accept { "Accept mode" } else { "Reject mode" };
    }
    pub(super) fn correct(&mut self) {
        self.mode = OwnerMode::Correct;
        self.status = "Correct mode: owner clamps Z=0";
    }
    pub(super) fn invalidate_selection(&mut self) {
        self.hover_stamp = None;
        self.hover_pixel = None;
        self.candidates = Candidates::default();
    }
    fn project(
        camera: &matplotlib_gx_core::solve::camera3d::Camera3d,
        size: PhysicalSize<u32>,
        xyz: Xyz,
    ) -> Option<[f64; 3]> {
        let [x, y, z] = divide_clip(camera.project_homogeneous(xyz)?, 1e-5)?;
        Some([
            (0.5 + 4. * x) * f64::from(size.width),
            (0.5 - 4. * y) * f64::from(size.height),
            z,
        ])
    }
    pub(super) fn hover(
        &mut self,
        request: Camera3dRequest,
        size: PhysicalSize<u32>,
        pixel: Pixel,
    ) {
        if self.active() {
            return;
        }
        if size.width == 0 || size.height == 0 || pixel.iter().any(|v| !v.is_finite()) {
            self.invalidate_selection();
            return;
        }
        let Ok(camera) = solve_camera3d(request) else {
            self.invalidate_selection();
            return;
        };
        let stamp = HoverStamp {
            matrix: camera.local_to_clip_matrix(),
            origin: camera.data_origin(),
            size: [size.width, size.height],
            generation: self.generation,
        };
        if self.hover_stamp.as_ref() == Some(&stamp) && self.hover_pixel == Some(pixel) {
            return;
        }
        self.invalidate_selection();
        let radius = f64::from(DIAMETER) / 2. + 3.;
        if self
            .projection
            .as_ref()
            .is_none_or(|(key, _)| *key != stamp)
        {
            self.projection = None;
            let Some(mut order) = DepthOrder::new(self.owner.iter().map(|s| s.xyz).collect())
            else {
                return;
            };
            if order.update(&camera).is_none() {
                return;
            }
            let points = order
                .indices()
                .iter()
                .enumerate()
                .filter_map(|(rank, &i)| {
                    let s = self.owner[i as usize];
                    let [x, y, _] = Self::project(&camera, size, s.xyz)?;
                    Some(ScreenPoint {
                        id: s.id,
                        pixel: [x, y],
                        rank: rank as u32,
                    })
                })
                .collect();
            let cache = match self.picker {
                Picker::Scan => Projected::Scan(points),
                Picker::Tiles(cell) => {
                    match ScreenIndex::build(points, stamp.size, radius, cell, 128 << 20) {
                        Ok(index) => Projected::Tiles(index),
                        Err(error) => {
                            eprintln!("C10 index rejected: {error:?}");
                            self.status = "Picking index rejected";
                            return;
                        }
                    }
                }
            };
            self.projection_builds += 1;
            self.projection = Some((stamp.clone(), cache));
        }
        let Some((_, cache)) = &self.projection else {
            return;
        };
        let ids = match cache {
            Projected::Scan(points) => linear_pick(points, pixel, radius),
            Projected::Tiles(index) => index.query(pixel).unwrap_or_default(),
        };
        self.candidates = Candidates::new(&ids);
        self.hover_stamp = Some(stamp);
        self.hover_pixel = Some(pixel);
    }
    pub(super) fn cycle(&mut self) {
        if !self.active() {
            self.candidates.cycle();
            self.status = "Candidate cycled; click to drag highlighted point";
        }
    }
    pub(super) fn press(
        &mut self,
        request: Camera3dRequest,
        size: PhysicalSize<u32>,
        press: Pixel,
    ) -> Option<()> {
        if self.active() {
            return None;
        }
        self.hover(request, size, press);
        let id = self.candidates.selected()?;
        let base = self.owner[*self.slots.get(&id)?];
        let camera = solve_camera3d(request).ok()?;
        // Screen-plane inverse is validated for this orthographic demo only.
        if !matches!(request.projection, Projection3d::Orthographic) {
            return None;
        }
        let m = camera.local_to_clip_matrix();
        let w = camera.project_homogeneous(base.xyz)?[3];
        let [x, y, z] = [0, 1, 2].map(|r| [m[r][0], m[r][1], m[r][2]]);
        let bx = cross(y, z);
        let by = cross(z, x);
        let det = dot(x, bx);
        if !det.is_finite() || det == 0. {
            return None;
        }
        let basis = [
            bx.map(|v| v / det * w / (4. * f64::from(size.width))),
            by.map(|v| -v / det * w / (4. * f64::from(size.height))),
        ];
        if !self.editor.begin(base) {
            return None;
        }
        self.motion.discard();
        self.drag = Some(Drag {
            anchor: base.xyz,
            press,
            basis,
        });
        self.status = "Preview";
        Some(())
    }
    pub(super) fn first_point(
        &self,
        request: Camera3dRequest,
        size: PhysicalSize<u32>,
    ) -> Option<Pixel> {
        let camera = solve_camera3d(request).ok()?;
        let [x, y, _] = Self::project(&camera, size, self.display_xyz(0))?;
        Some([x, y])
    }
    pub(super) fn trace_view(
        &self,
        request: Camera3dRequest,
        size: PhysicalSize<u32>,
    ) -> super::trace::View {
        let p = self.editor.preview();
        super::trace::View {
            phase: self.editor.phase(),
            selected: self.selected(),
            request: p.map(|p| p.request),
            target: p.map(|p| p.base.id),
            point: self.first_point(request, size),
            xyz: Some(p.map_or(self.owner[0].xyz, |p| p.xyz)),
            status: self.status,
        }
    }
    pub(super) fn queue_motion(&mut self, pixel: Pixel) -> bool {
        self.dragging() && self.motion.push(pixel)
    }
    pub(super) fn flush_motion(&mut self) -> bool {
        if !self.dragging() {
            self.motion.discard();
            return false;
        }
        let Some(pixel) = self.motion.take() else {
            return false;
        };
        let before = self.editor.preview();
        self.motion(pixel);
        self.editor.preview() != before
    }
    pub(super) fn next_deadline(&self) -> Option<Instant> {
        self.replies.front().map(|r| r.due)
    }
    pub(super) fn scheduling_stats(
        &self,
    ) -> (matplotlib_gx_core::interaction::MotionStats, usize, u64) {
        (self.motion.stats(), self.queue_peak, self.queue_rejected)
    }
    pub(super) fn motion(&mut self, pixel: Pixel) {
        let Some(p) = &self.drag else {
            return;
        };
        let [dx, dy] = std::array::from_fn(|i| pixel[i] - p.press[i]);
        self.editor.motion(std::array::from_fn(|i| {
            p.anchor[i] + dx * p.basis[0][i] + dy * p.basis[1][i]
        }));
    }
    pub(super) fn cancel(&mut self) {
        self.editor.cancel();
        self.drag = None;
        self.motion.discard();
        self.invalidate_selection();
        self.status = "Cancelled";
        // Keep scheduled replies so the harness can demonstrate late-result safety.
    }
    pub(super) fn release(&mut self) {
        self.release_at(Instant::now());
    }
    fn release_at(&mut self, now: Instant) {
        if !self.dragging() {
            return;
        }
        self.flush_motion();
        if self.replies.len() >= REPLY_CAPACITY {
            self.cancel();
            self.queue_rejected += 1;
            self.status = "Owner queue full; edit cancelled";
            return;
        }
        if let Some(proposal) = self.editor.release() {
            self.drag = None;
            let scheduled = Scheduled {
                due: now + DELAY,
                proposal,
                mode: self.mode,
            };
            let index = self
                .replies
                .iter()
                .position(|r| r.due > scheduled.due)
                .unwrap_or(self.replies.len());
            self.replies.insert(index, scheduled);
            self.queue_peak = self.queue_peak.max(self.replies.len());
            self.status = "Pending owner (600 ms); Esc cancels";
        }
    }
    pub(super) fn begin_timed_smoke(&mut self, request: Camera3dRequest, size: PhysicalSize<u32>) {
        // Acquisition may skip while the window's submitted-frame count stays 30.
        if self.timed_smoke.is_some() || self.timed_complete {
            return;
        }
        assert!(!self.active());
        self.mode = OwnerMode::Correct;
        let camera = solve_camera3d(request).unwrap();
        let [x, y, _] = Self::project(&camera, size, self.owner[1].xyz).unwrap();
        self.press(request, size, [x, y]).unwrap();
        if self.owner.len() == 3 {
            assert_eq!(self.editor.preview().unwrap().base.id, 42);
        }
        self.motion([x + 25., y - 20.]);
        let now = Instant::now();
        self.release_at(now);
        self.timed_smoke = Some((now, self.editor.preview().unwrap().request));
    }
    pub(super) fn timed_finished(&self) -> bool {
        self.timed_complete
    }
    pub(super) fn tick(&mut self, now: Instant) -> bool {
        let mut changed = false;
        while self.replies.front().is_some_and(|r| r.due <= now) {
            let Scheduled {
                proposal: p, mode, ..
            } = self.replies.pop_front().unwrap();
            // Simulated owner policy creates an authoritative reply; core only validates.
            let reply = if matches!(mode, OwnerMode::Reject) {
                Reply::Reject
            } else {
                let xyz = if matches!(mode, OwnerMode::Correct) {
                    [p.xyz[0], p.xyz[1], 0.]
                } else {
                    p.xyz
                };
                match p.base.revision.checked_add(1) {
                    Some(revision) => Reply::Accept(Snapshot {
                        revision,
                        xyz,
                        ..p.base
                    }),
                    None => Reply::Reject,
                }
            };
            let current = self.slots.get(&p.base.id).map(|&i| self.owner[i]);
            let result = self.editor.resolve(p.request, current, reply);
            if let Some((start, request)) = self
                .timed_smoke
                .filter(|(_, request)| *request == p.request)
            {
                assert_eq!(request, p.request);
                assert!(now.duration_since(start) >= DELAY);
                self.timed_smoke = None;
                if result == Resolution::Ignored {
                    println!("C10 timed smoke capture cancelled by host; retrying within watchdog");
                    changed = true;
                    continue;
                }
                assert!(
                    matches!(result,Resolution::Accepted(s) if s.xyz[2]==0.),
                    "unexpected timed result: {result:?}"
                );
                self.timed_complete = true;
                println!(
                    "C10 live event-loop owner confirmation after {:.1} ms (timer observation, not display latency)",
                    now.duration_since(start).as_secs_f64() * 1000.
                );
            }
            match result {
                Resolution::Accepted(s) => {
                    self.install_owner(s);
                    self.status = if matches!(mode, OwnerMode::Correct) {
                        "Corrected"
                    } else {
                        "Accepted"
                    };
                }
                Resolution::Ignored => {
                    println!("ignored late/unknown owner reply {}", p.request);
                    continue;
                }
                Resolution::Rejected => self.status = "Rejected",
                Resolution::Stale => self.status = "Stale",
                Resolution::Deleted => self.status = "Deleted",
                Resolution::Invalid => self.status = "Invalid owner reply",
            }
            changed = true;
            self.invalidate_selection();
            println!(
                "C10 request {} point {}: {:?}",
                p.request, p.base.id, result
            );
        }
        changed
    }
    pub(super) fn external_update(&mut self) {
        // Simulated source update; cancel immediately rather than waiting for reply.
        let mut s = self.owner[0];
        if let Some(revision) = s.revision.checked_add(1) {
            s.revision = revision;
            s.xyz[2] += 0.1;
            self.install_owner(s);
        }
        let current = self
            .editor
            .preview()
            .and_then(|p| self.slots.get(&p.base.id).map(|&i| self.owner[i]));
        if self.editor.invalidate(current) {
            self.drag = None;
            self.motion.discard();
        }
        self.invalidate_selection();
        self.status = "External owner update";
    }
    pub(super) fn overlap(&mut self, request: Camera3dRequest) {
        if self.active() {
            return;
        }
        let Ok(camera) = solve_camera3d(request) else {
            return;
        };
        let m = camera.local_to_clip_matrix();
        let ray = cross([m[0][0], m[0][1], m[0][2]], [m[1][0], m[1][1], m[1][2]]);
        let length = dot(ray, ray).sqrt();
        if !length.is_finite() || length == 0. {
            return;
        }
        let Some(mut s) = self.owner.get(2).copied() else {
            return;
        };
        let Some(revision) = s.revision.checked_add(1) else {
            return;
        };
        s.revision = revision;
        s.xyz = std::array::from_fn(|i| self.owner[0].xyz[i] + 0.45 * ray[i] / length);
        self.install_owner(s);
        self.invalidate_selection();
        self.status = "A/C overlap: hover then Tab to cycle";
    }
    fn apply_line_refs(refs: &PointRefs, line: &mut [Xyz; 2], id: u64, xyz: Xyz) {
        for link in refs.get(id) {
            if link.kind == PointRefKind::Line3d && link.primitive == LINE_ID {
                // Only this fixed fixture registers its two valid source slots.
                line[link.slot] = xyz;
            }
        }
    }
    // The renderer callback must atomically install the prepared scatter or
    // leave the old resident object intact. Line topology is unchanged.
    fn replace_scene(
        &mut self,
        owner: Vec<Snapshot>,
        install: impl FnOnce(&[Scatter3dPoint]) -> Result<(), RenderError>,
    ) -> Result<(), RenderError> {
        const MAX_POINTS: usize = 1_000_000;
        const MAX_RETIRED: usize = 2_000_000;
        let reject = |msg: &str| RenderError::Scatter3d(msg.into());
        if !(2..=MAX_POINTS).contains(&owner.len()) {
            return Err(reject("scene requires 2..=1000000 points"));
        }
        let generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| reject("scene generation exhausted"))?;
        let mut slots = HashMap::with_capacity(owner.len());
        for (i, s) in owner.iter().enumerate() {
            if !s.xyz.iter().all(|v| v.is_finite())
                || self.retired.contains(&s.id)
                || slots.insert(s.id, i).is_some()
            {
                return Err(reject("nonfinite coordinate, retired ID or duplicate ID"));
            }
        }
        let retired_now = || {
            self.slots
                .keys()
                .copied()
                .filter(|id| !slots.contains_key(id))
        };
        if retired_now().count() > MAX_RETIRED - self.retired.len() {
            return Err(reject("retired point ID budget exhausted"));
        }
        let points: Vec<_> = owner
            .iter()
            .enumerate()
            .map(|(i, s)| Scatter3dPoint {
                xyz: s.xyz,
                rgba: Self::point_color(i),
            })
            .collect();
        install(&points)?;
        self.retired.extend(retired_now());
        self.cancel();
        self.timed_smoke = None;
        self.refs.clear();
        self.projection = None;
        self.owner = owner;
        self.slots = slots;
        self.generation = generation;
        self.dirty.get_mut().clear();
        self.overlay.set(Some((None, None)));
        self.status = "Scene replaced";
        Ok(())
    }
    pub(super) fn smoke_replace_scene(
        &mut self,
        gx: &mut SurfaceRenderer<'_>,
    ) -> Result<(), RenderError> {
        let mut next = self.owner.clone();
        next.swap(0, 2);
        let before = gx.scatter3d_transfer_stats();
        self.replace_scene(next, |points| gx.set_scatter3d(points, DIAMETER))?;
        let delta = gx.scatter3d_transfer_stats().delta_since(before);
        assert_eq!(delta.map(|d| d.source_bytes), Some(96));
        assert_eq!(self.slots[&41], 2);
        println!(
            "C10 resident scene replacement: reordered IDs, 96 source bytes, detached references"
        );
        Ok(())
    }
    pub(super) fn soak_step(
        &mut self,
        step: u64,
        camera: &mut Camera3dRequest,
        size: PhysicalSize<u32>,
        gx: &mut SurfaceRenderer<'_>,
    ) -> Result<bool, RenderError> {
        match step % 6 {
            0 => {
                camera.azim_deg += 1.;
                self.invalidate_selection();
            }
            1 | 3 => {
                if self.active() {
                    return Ok(false);
                }
                let view = solve_camera3d(*camera).unwrap();
                let Some([x, y, _]) = Self::project(&view, size, self.owner[0].xyz) else {
                    return Ok(false);
                };
                if self.press(*camera, size, [x, y]).is_none() {
                    return Ok(false);
                }
                self.mode(true);
                self.queue_motion([x + 4., y - 3.]);
            }
            2 => {
                if !self.dragging() {
                    return Ok(false);
                }
                self.release();
            }
            4 => {
                if !self.dragging() {
                    return Ok(false);
                }
                self.cancel();
            }
            _ => {
                let mut next = self.owner.clone();
                next.swap(0, 1);
                self.replace_scene(next, |points| gx.set_scatter3d(points, DIAMETER))?;
            }
        }
        Ok(true)
    }
    fn point_color(i: usize) -> [f32; 4] {
        [
            [1., 0.62, 0.2, 1.],
            [0.32, 0.82, 1., 1.],
            [0.35, 1., 0.5, 1.],
        ][i % 3]
    }
    fn install_owner(&mut self, snapshot: Snapshot) {
        let i = self.slots[&snapshot.id];
        if self.owner[i] != snapshot {
            self.generation = self
                .generation
                .checked_add(1)
                .expect("demo generation exhausted");
            self.owner[i] = snapshot;
            self.dirty.get_mut().insert(i);
        }
        Self::apply_line_refs(&self.refs, &mut self.line_base, snapshot.id, snapshot.xyz);
    }
    fn display_line(&self) -> [Xyz; 2] {
        let mut line = self.line_base;
        if let Some(p) = self.editor.preview() {
            Self::apply_line_refs(&self.refs, &mut line, p.base.id, p.xyz);
        }
        line
    }
    fn display_xyz(&self, i: usize) -> Xyz {
        let s = self.owner[i];
        self.editor
            .preview()
            .filter(|p| p.base.id == s.id)
            .map_or(s.xyz, |p| p.xyz)
    }
    #[cfg(test)]
    fn display(&self) -> Vec<Xyz> {
        (0..self.owner.len()).map(|i| self.display_xyz(i)).collect()
    }
    pub(super) fn upload(&self, gx: &mut SurfaceRenderer<'_>) -> Result<(), RenderError> {
        let endpoints = self.display_line();
        if let Some(previous) = self.line_shadow.get() {
            let patches: Vec<_> = endpoints
                .iter()
                .enumerate()
                .filter(|(i, p)| **p != previous[*i])
                .map(|(i, &p)| (i, p))
                .collect();
            if !patches.is_empty() {
                gx.update_line3d_points(&patches)?;
            }
        } else {
            gx.set_line3d(
                &endpoints,
                Stroke3dStyle {
                    width_px: 3.,
                    rgb_srgb: [0.72, 0.83, 1.],
                    appearance: LineAppearance::default(),
                    projected_bounds: [[-0.125, 0.125]; 2],
                },
            )?;
        }
        self.line_shadow.set(Some(endpoints));
        let preview = self.editor.preview();
        let selected = preview
            .map(|p| p.base.id)
            .or_else(|| self.candidates.selected());
        let scatter = |i: usize| Scatter3dPoint {
            xyz: self.display_xyz(i),
            rgba: if selected == Some(self.owner[i].id) {
                [1.; 4]
            } else {
                Self::point_color(i)
            },
        };
        let mut dirty = self.dirty.borrow_mut();
        if let Some((old_selected, old_preview)) = self.overlay.get() {
            if old_selected != selected {
                dirty.extend(
                    [old_selected, selected]
                        .into_iter()
                        .flatten()
                        .filter_map(|id| self.slots.get(&id).copied()),
                );
            }
            if old_preview != preview {
                dirty.extend(
                    [old_preview, preview]
                        .into_iter()
                        .flatten()
                        .filter_map(|p| self.slots.get(&p.base.id).copied()),
                );
            }
            if !dirty.is_empty() {
                gx.update_scatter3d_points(
                    &dirty.iter().map(|&i| (i, scatter(i))).collect::<Vec<_>>(),
                )?;
            }
        } else {
            gx.set_scatter3d(
                &(0..self.owner.len()).map(scatter).collect::<Vec<_>>(),
                DIAMETER,
            )?;
        }
        dirty.clear();
        self.overlay.set(Some((selected, preview)));
        Ok(())
    }
    pub(super) fn fixture_len(&self) -> usize {
        self.owner.len()
    }
    pub(super) fn exercise_dense(
        &mut self,
        request: Camera3dRequest,
        size: PhysicalSize<u32>,
        mut frame: impl FnMut(&Self) -> matplotlib_gx_core::render::Transfer3dStats,
    ) {
        let camera = solve_camera3d(request).unwrap();
        let [x, y, _] = Self::project(&camera, size, self.owner[0].xyz).unwrap();
        let start = Instant::now();
        self.press(request, size, [x, y]).unwrap();
        let pick_ms = start.elapsed().as_secs_f64() * 1000.;
        let base = self.editor.preview().unwrap().base;
        let before = frame(self);
        let start = Instant::now();
        assert!(self.queue_motion([x + 12., y - 7.]));
        assert!(self.flush_motion());
        let delta = frame(self).delta_since(before).unwrap();
        let submit_ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(
            (delta.source_bytes, delta.index_bytes),
            (32, self.owner.len() as u64 * 4)
        );
        assert_eq!(
            (
                delta.buffer_creations,
                delta.bind_group_creations,
                delta.sort_rebuilds
            ),
            (0, 0, 1)
        );
        let now = Instant::now();
        self.release_at(now);
        let proposed = self.editor.preview().unwrap();
        assert_eq!(proposed.base, base);
        assert!(self.tick(now + DELAY));
        assert_eq!(self.owner[self.slots[&base.id]].xyz, proposed.xyz);
        frame(self);
        println!(
            "C10 dense drag points={} pick_handler_ms={pick_ms:.3} input_to_submit_ms={submit_ms:.3} {delta:?}",
            self.owner.len()
        );
    }
    pub(super) fn exercise(
        &mut self,
        request: Camera3dRequest,
        size: PhysicalSize<u32>,
        mut frame: impl FnMut(
            &Self,
        ) -> (
            matplotlib_gx_core::render::Transfer3dStats,
            matplotlib_gx_core::render::Transfer3dStats,
        ),
    ) {
        let now = Instant::now();
        let start = self.owner.clone();
        let camera = solve_camera3d(request).unwrap();
        let [x, y, z] = Self::project(&camera, size, start[0].xyz).unwrap();
        assert!(self.press(request, size, [0., 0.]).is_none());
        self.press(request, size, [x, y]).unwrap();
        let (before_scatter, before_line) = frame(self);
        let motion_before = self.motion.stats();
        for i in 1..=1000 {
            let t = f64::from(i) / 1000.;
            self.queue_motion([x + 60. * t, y - 40. * t]);
        }
        assert!(self.flush_motion());
        let motion_after = self.motion.stats();
        assert_eq!(
            (
                motion_after.inputs - motion_before.inputs,
                motion_after.coalesced - motion_before.coalesced,
                motion_after.consumed - motion_before.consumed
            ),
            (1000, 999, 1)
        );
        println!("C10 synthetic motion burst: 1000 inputs, 999 coalesced, 1 consumed");
        let [px, py, pz] = Self::project(&camera, size, self.display_xyz(0)).unwrap();
        assert!(
            (px - x - 60.).abs() < 1e-8 && (py - y + 40.).abs() < 1e-8 && (pz - z).abs() < 1e-8
        );
        assert_eq!(self.owner, start);
        assert_eq!(self.display_xyz(1), start[1].xyz);
        let (scatter, line) = frame(self);
        let sd = scatter.delta_since(before_scatter).unwrap();
        let ld = line.delta_since(before_line).unwrap();
        assert_eq!(
            (
                sd.source_bytes,
                sd.source_writes,
                ld.source_bytes,
                ld.source_writes
            ),
            (32, 1, 16, 1)
        );
        assert_eq!(
            (
                sd.buffer_creations,
                sd.bind_group_creations,
                ld.buffer_creations,
                ld.bind_group_creations
            ),
            (0, 0, 0, 0)
        );
        println!("C10 endpoint drag actual scatter={sd:?}; line={ld:?}");
        self.release_at(now);
        assert_eq!(self.editor.phase(), Phase::Pending);
        frame(self);
        assert!(self.tick(now + DELAY));
        assert_ne!(self.owner[0], start[0]);
        frame(self);
        let accepted = self.owner.clone();
        for mode in [OwnerMode::Reject, OwnerMode::Correct] {
            self.mode = mode;
            let [x, y, _] = Self::project(&camera, size, self.owner[0].xyz).unwrap();
            self.press(request, size, [x, y]).unwrap();
            self.motion([x - 35., y + 25.]);
            self.release_at(now);
            frame(self);
            self.tick(now + DELAY);
            frame(self);
            if matches!(mode, OwnerMode::Reject) {
                assert_eq!(self.owner, accepted);
            } else {
                assert_eq!(self.owner[0].xyz[2], 0.);
            }
        }
        self.mode = OwnerMode::Accept;
        let [x, y, _] = Self::project(&camera, size, self.owner[0].xyz).unwrap();
        self.press(request, size, [x, y]).unwrap();
        self.motion([x + 15., y]);
        self.release_at(now);
        self.external_update();
        let external = self.owner.clone();
        assert!(!self.tick(now + DELAY));
        assert_eq!(self.owner, external);
        frame(self);
        self.press(
            request,
            size,
            Self::project(&camera, size, self.owner[0].xyz).unwrap()[..2]
                .try_into()
                .unwrap(),
        )
        .unwrap();
        self.release_at(now);
        self.cancel();
        assert!(!self.tick(now + DELAY));
        frame(self);
        self.overlap(request);
        let [x, y, _] = Self::project(&camera, size, self.owner[0].xyz).unwrap();
        self.hover(request, size, [x, y]);
        let top = self.candidates.selected();
        frame(self);
        self.cycle();
        assert_ne!(self.candidates.selected(), top);
        frame(self);
        println!(
            "C10 delayed accept/reject/correct/cancel/external-update and overlap cycling smoke passed"
        );
    }
}
