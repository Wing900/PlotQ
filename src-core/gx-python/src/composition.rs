//! Figure protocol validation and accepted view identity history; no GPU submit.
use crate::figure_session::{FigureSessionState, SharedFigure};
pub(crate) use crate::figure_session::{MAX_INPUTS, MAX_VIEWS};
use crate::rendering::{required, value};
use matplotlib_gx_core::model::figure::{
    Consumption, Domain, Domains, FigureSnapshot, InputKind, InputMutation,
    declarations::{Declaration, ViewDeclaration},
};
use matplotlib_gx_core::render::{
    backends::scene3d::Scene3d,
    chart::composition::{
        self, CompositionColor, CompositionTarget, FigureComposition, FigureNode, LiveView,
        PhysicalRect, PlanBudget, PlanStep, ViewContent, ViewId, ViewKind, ViewSnapshot,
    },
};
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};
use std::collections::HashMap;
const MAX_NODES: usize = 65536;
const MAX_ITEMS: usize = 262144;

pub(crate) struct CompositionState {
    pub owner: u64,
    pub target_generation: u64,
    pub revision: u64,
    pub accepted_font_generation: Option<u64>,
    pub live: HashMap<u32, LiveView>,
    pub session: SharedFigure,
    legacy_id: Option<ViewId>,
    pub scenes: HashMap<ViewId, Scene3d>,
}

pub(crate) struct Candidate {
    pub revision: u64,
    pub live: HashMap<u32, LiveView>,
    pub active_count: usize,
    pub inputs: FigureSnapshot<Declaration>,
    pub text: crate::text_authority::TextSnapshot,
    pub consumed: Vec<Consumption>,
    pub scene_commands: HashMap<ViewId, crate::figure_inputs::scenes::SceneCommands>,
}

pub(crate) struct Decoded<'py> {
    pub candidate: Candidate,
    pub entries: Vec<FrameEntry<'py>>,
}

#[derive(Clone)]
pub(crate) enum FrameEntry<'py> {
    Item(Bound<'py, PyDict>),
    Scene {
        id: ViewId,
        clip: Option<matplotlib_gx_core::draw::clip::ClipRect>,
    },
}

fn frame_items<'py>(
    items: &Bound<'py, PyList>,
    view: Option<ViewId>,
) -> PyResult<Vec<FrameEntry<'py>>> {
    items
        .iter()
        .map(|item| {
            let item = item.cast_into::<PyDict>()?;
            if required(&item, "kind")?.extract::<String>()? != "scene3d" {
                return Ok(FrameEntry::Item(item));
            }
            let id = view_id(&required(&item, "view_id")?)?;
            if Some(id) != view {
                return Err(value("foreign scene view reference"));
            }
            Ok(FrameEntry::Scene {
                id,
                clip: crate::rendering::clip(&item)?,
            })
        })
        .collect()
}

pub(crate) use crate::protocol::{id_tuple, view_id};
fn kind(value_: &Bound<'_, PyAny>) -> PyResult<ViewKind> {
    match value_.extract::<String>()?.as_str() {
        "cartesian2d" => Ok(ViewKind::Cartesian2d),
        "scene3d" => Ok(ViewKind::Scene3d),
        _ => Err(value("unsupported composition view kind")),
    }
}
fn rect(value_: &Bound<'_, PyAny>) -> PyResult<PhysicalRect> {
    let [x, y, width, height] = value_.extract()?;
    Ok(PhysicalRect {
        x,
        y,
        width,
        height,
    })
}

impl CompositionState {
    pub fn new(session: Option<SharedFigure>) -> PyResult<Self> {
        let session = match session {
            Some(session) => session,
            None => FigureSessionState::create()?,
        };
        session
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?
            .ensure_open()?;
        let owner = session
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?
            .owner;
        Ok(Self {
            owner,
            target_generation: 0,
            revision: 0,
            accepted_font_generation: None,
            live: HashMap::new(),
            session,
            legacy_id: None,
            scenes: HashMap::new(),
        })
    }

    pub fn accept(&mut self, candidate: Candidate) {
        self.accepted_font_generation = Some(candidate.text.generation);
        self.revision = candidate.revision;
        self.live = candidate.live;
        self.scenes.retain(|id, _| {
            self.live
                .get(&id.slot)
                .is_some_and(|entry| entry.id == *id && entry.kind == ViewKind::Scene3d)
        });
    }

    /// Old ABI entries describe a complete one-view Figure through this protocol.
    pub fn wrap_legacy<'py>(
        &mut self,
        py: Python<'py>,
        items: &Bound<'py, PyList>,
        kind_: ViewKind,
        size: [u32; 2],
        background: [u8; 4],
        dpi: f64,
    ) -> PyResult<Bound<'py, PyDict>> {
        let mut session = self
            .session
            .try_borrow_mut()
            .map_err(|_| value("Figure session already borrowed"))?;
        let reusable = self.legacy_id.filter(|id| matches!(session.inputs.input(*id), Ok(Declaration::View(view)) if view.kind == kind_));
        let view_id = if let Some(id) = reusable {
            id
        } else {
            let mut changes = Vec::new();
            if let Some(id) = self
                .legacy_id
                .filter(|id| session.inputs.input(*id).is_ok())
            {
                changes.push(InputMutation::Remove(id));
            }
            changes.push(InputMutation::Create {
                kind: InputKind::View,
                input: Declaration::View(ViewDeclaration::empty(kind_)),
            });
            let expected_revision = session.inputs.revision();
            let result = session
                .inputs
                .apply_batch(expected_revision, changes)
                .map_err(value)?;
            let id = result.created[0];
            self.legacy_id = Some(id);
            id
        };
        let id = id_tuple(view_id);
        let kind_ = if kind_ == ViewKind::Scene3d {
            "scene3d"
        } else {
            "cartesian2d"
        };
        let entry = PyDict::new(py);
        entry.set_item("id", id)?;
        entry.set_item("kind", kind_)?;
        let view = entry.copy()?;
        let rectangle = [0.0, 0.0, f64::from(size[0]), f64::from(size[1])];
        view.set_item("viewport", rectangle)?;
        view.set_item("clip", rectangle)?;
        view.set_item("items", items)?;
        if kind_ == "scene3d" {
            for item in items.iter() {
                let item = item.cast_into::<PyDict>()?;
                if required(&item, "kind")?.extract::<String>()? == "scene3d" {
                    item.set_item("view_id", id)?;
                    let scene = required(&item, "scene")?.cast_into::<PyDict>()?;
                    let clipping: [u32; 4] = required(&scene, "clip")?.extract()?;
                    view.set_item("clip", clipping.map(f64::from))?;
                }
            }
        }
        let node = PyDict::new(py);
        node.set_item("view", id)?;
        let protocol = PyDict::new(py);
        protocol.set_item("schema_version", 1)?;
        protocol.set_item("owner", self.owner)?;
        protocol.set_item("target_generation", self.target_generation)?;
        protocol.set_item("background", background)?;
        protocol.set_item("dpi", dpi)?;
        protocol.set_item(
            "revision",
            self.revision
                .checked_add(1)
                .ok_or_else(|| value("Figure revision exhausted"))?,
        )?;
        protocol.set_item("live", PyList::new(py, [entry])?)?;
        protocol.set_item("views", PyList::new(py, [view])?)?;
        protocol.set_item("order", PyList::new(py, [node])?)?;
        protocol.set_item("decorations", PyList::empty(py))?;
        let result = PyDict::new(py);
        result.set_item("composition", protocol)?;
        Ok(result)
    }

    pub fn decode<'py>(
        &self,
        description: &Bound<'py, PyDict>,
        size: [u32; 2],
        samples: u32,
        background: [u8; 4],
        dpi: f64,
    ) -> PyResult<Decoded<'py>> {
        // Freeze native input identity before any Python declaration conversion.
        // Reentrant updates during parsing remain newer than this snapshot.
        let (inputs, text) = {
            let state = self
                .session
                .try_borrow()
                .map_err(|_| value("Figure session already mutably borrowed"))?;
            state.ensure_open()?;
            (
                state.inputs.snapshot().map_err(value)?,
                crate::text_authority::borrow_text(&state.text)?.snapshot()?,
            )
        };
        let protocol = required(description, "composition")?.cast_into::<PyDict>()?;
        let owner: u64 = required(&protocol, "owner")?.extract()?;
        let generation: u64 = required(&protocol, "target_generation")?.extract()?;
        let revision: u64 = required(&protocol, "revision")?.extract()?;
        let requested_background: [u8; 4] = required(&protocol, "background")?.extract()?;
        let requested_dpi: f64 = required(&protocol, "dpi")?.extract()?;
        if owner != self.owner || generation != self.target_generation || revision <= self.revision
        {
            return Err(value(
                "foreign/stale Figure owner, target generation or revision",
            ));
        }
        if requested_background != background || requested_dpi != dpi {
            return Err(value("stale Figure background or DPI snapshot"));
        }
        let live_list = required(&protocol, "live")?.cast_into::<PyList>()?;
        if live_list.len() > MAX_VIEWS {
            return Err(value("live view budget exceeded"));
        }
        let mut live = Vec::with_capacity(live_list.len());
        for entry in live_list.iter() {
            let d = entry.cast_into::<PyDict>()?;
            let id = view_id(&required(&d, "id")?)?;
            let kind_ = kind(&required(&d, "kind")?)?;
            match inputs.get(id).map(|input| input.input()) {
                Some(Declaration::View(view)) if view.kind == kind_ => {}
                _ => return Err(value("view declaration kind differs from native registry")),
            }
            live.push(LiveView { id, kind: kind_ });
        }
        let view_list = required(&protocol, "views")?.cast_into::<PyList>()?;
        let decoration_list = required(&protocol, "decorations")?.cast_into::<PyList>()?;
        let order_list = required(&protocol, "order")?.cast_into::<PyList>()?;
        if view_list.len() > MAX_VIEWS
            || decoration_list.len() > MAX_NODES
            || order_list.len() > MAX_NODES
        {
            return Err(value("composition metadata budget exceeded"));
        }
        let captured = crate::figure_inputs::scenes::capture(
            &self.session,
            &view_list,
            inputs,
            MAX_ITEMS,
            size,
        )?;
        let inputs = captured.inputs;
        let mut scene_commands = captured.commands;
        let indices: Vec<_> = (0..view_list.len()).collect();
        let mut views = Vec::with_capacity(view_list.len());
        let mut payloads = Vec::with_capacity(view_list.len());
        let mut total_items = 0usize;
        for (index, entry) in view_list.iter().enumerate() {
            let d = entry.cast_into::<PyDict>()?;
            let id = view_id(&required(&d, "id")?)?;
            let kind_ = kind(&required(&d, "kind")?)?;
            let items = required(&d, "items")?.cast_into::<PyList>()?;
            total_items = total_items
                .checked_add(items.len())
                .ok_or_else(|| value("item count overflow"))?;
            if total_items > MAX_ITEMS {
                return Err(value("Figure item budget exceeded"));
            }
            let owned_items = frame_items(&items, Some(id))?;
            let scenes = owned_items
                .iter()
                .filter(|item| matches!(item, FrameEntry::Scene { .. }))
                .count();
            let viewport = rect(&required(&d, "viewport")?)?;
            let expected = usize::from(
                kind_ == ViewKind::Scene3d && viewport.width > 0.0 && viewport.height > 0.0,
            );
            if scenes != expected {
                return Err(value("view adapter/scene node mismatch"));
            }
            views.push(ViewSnapshot {
                id,
                viewport,
                clip: rect(&required(&d, "clip")?)?,
                content: if kind_ == ViewKind::Scene3d {
                    ViewContent::Scene3d(&indices[index])
                } else {
                    ViewContent::Cartesian2d(&indices[index])
                },
            });
            payloads.push(owned_items);
        }
        let mut decorations = Vec::with_capacity(decoration_list.len());
        for entry in decoration_list.iter() {
            let items = entry.cast_into::<PyList>()?;
            total_items = total_items
                .checked_add(items.len())
                .ok_or_else(|| value("item count overflow"))?;
            if total_items > MAX_ITEMS {
                return Err(value("Figure item budget exceeded"));
            }
            decorations.push(frame_items(&items, None)?);
        }
        let decoration_indices: Vec<_> = (0..decorations.len()).collect();
        let mut order = Vec::with_capacity(order_list.len());
        for entry in order_list.iter() {
            let d = entry.cast_into::<PyDict>()?;
            match (d.get_item("view")?, d.get_item("decoration")?) {
                (Some(id), None) => order.push(FigureNode::View(view_id(&id)?)),
                (None, Some(index)) => order.push(FigureNode::Decoration(index.extract()?)),
                _ => return Err(value("Figure node requires exactly one typed reference")),
            }
        }
        let frame = FigureComposition {
            schema_version: required(&protocol, "schema_version")?.extract()?,
            owner,
            revision,
            background: background.map(|v| f64::from(v) / 255.0),
            target: CompositionTarget {
                generation,
                size,
                samples,
                color: CompositionColor::FigureSrgb,
            },
            live: &live,
            views: &views,
            decorations: &decoration_indices,
            order: &order,
        };
        let plan = composition::compile(
            &frame,
            PlanBudget {
                live_views: MAX_VIEWS,
                nodes: MAX_NODES,
                target_dimension: 16384,
                target_pixels: 64 * 1024 * 1024,
            },
        )
        .map_err(value)?;
        let mut entries = Vec::with_capacity(total_items);
        let mut consumed = Vec::new();
        consumed.try_reserve(views.len()).map_err(value)?;
        for step in plan.steps() {
            if let PlanStep::View {
                snapshot,
                scissor: Some(_),
                ..
            } = step
            {
                // Scene solving acknowledges Camera/Layout below using its
                // actual viewport; an outer scissor alone does not demand them.
                consumed.push(Consumption {
                    id: snapshot.id,
                    domains: Domains::one(Domain::Structure),
                });
            }
            let items = match step {
                PlanStep::View { snapshot, .. } => match snapshot.content {
                    ViewContent::Cartesian2d(index) | ViewContent::Scene3d(index) => {
                        &payloads[*index]
                    }
                },
                PlanStep::Decoration(index) => &decorations[**index],
            };
            if entries
                .len()
                .checked_add(items.len())
                .is_none_or(|n| n > MAX_ITEMS)
            {
                return Err(value("expanded Figure item budget exceeded"));
            }
            for entry in items.iter() {
                if let FrameEntry::Scene { id, .. } = entry {
                    let PlanStep::View { scissor, .. } = step else {
                        return Err(value("scene node cannot be a Figure decoration"));
                    };
                    scene_commands
                        .get_mut(id)
                        .ok_or_else(|| value("missing captured scene commands"))?
                        .clip = scissor.unwrap_or([0; 4]);
                }
                entries.push(entry.clone());
            }
        }
        let mut accepted_live = HashMap::new();
        accepted_live.try_reserve(live.len()).map_err(value)?;
        for entry in live {
            accepted_live.insert(entry.id.slot, entry);
        }
        Ok(Decoded {
            candidate: Candidate {
                revision,
                active_count: views.len(),
                live: accepted_live,
                inputs,
                text,
                consumed,
                scene_commands,
            },
            entries,
        })
    }
}
