//! Thin Python declarations for the Figure-owned native input registry.
pub(crate) mod cameras;
#[cfg(feature = "render")]
mod scene_geometry;
#[cfg(feature = "render")]
pub(crate) mod scenes;
use crate::{
    figure_session::FigureSessionState,
    protocol::{id_tuple, view_id},
    protocol::{required, value},
};
use matplotlib_gx_core::{
    model::{
        composition::ViewKind,
        figure::{
            Domain, Domains, InputKind, InputMutation, InputUpdate, SharedKind, SharedOwnerId,
            declarations::{
                AxisData, AxisMember, Coordinate, Declaration, SharedRangeDeclaration,
                ViewDeclaration,
            },
        },
    },
    solve::{AxisRange, scale::Scale},
};
use numpy::PyReadonlyArray1;
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};
use std::sync::Arc;

pub(crate) fn transition(
    state: &mut FigureSessionState,
    removed: Vec<(u64, u32, u64)>,
    kinds: Vec<String>,
) -> PyResult<Vec<(u64, u32, u64)>> {
    let mut changes: Vec<_> = removed
        .into_iter()
        .map(|(owner, slot, generation)| {
            InputMutation::Remove(matplotlib_gx_core::model::figure::ViewId {
                owner,
                slot,
                generation,
            })
        })
        .collect();
    for kind in kinds {
        let kind = match kind.as_str() {
            "cartesian2d" => ViewKind::Cartesian2d,
            "scene3d" => ViewKind::Scene3d,
            _ => return Err(value("unsupported native view kind")),
        };
        changes.push(InputMutation::Create {
            kind: InputKind::View,
            input: Declaration::View(ViewDeclaration::empty(kind)),
        });
    }
    Ok(state
        .inputs
        .apply_batch(state.inputs.revision(), changes)
        .map_err(value)?
        .created
        .into_iter()
        .map(id_tuple)
        .collect())
}

pub(crate) fn allocate(
    state: &mut FigureSessionState,
    kinds: Vec<String>,
) -> PyResult<Vec<(u64, u32, u64)>> {
    transition(state, Vec::new(), kinds)
}
pub(crate) fn release(state: &mut FigureSessionState, ids: Vec<(u64, u32, u64)>) -> PyResult<()> {
    transition(state, ids, Vec::new())?;
    Ok(())
}

fn coordinate(name: &str) -> PyResult<(Coordinate, usize)> {
    match name {
        "x" => Ok((Coordinate::X, 0)),
        "y" => Ok((Coordinate::Y, 1)),
        "z" => Ok((Coordinate::Z, 2)),
        _ => Err(value("coordinate must be x, y or z")),
    }
}

fn expected(state: &FigureSessionState, revision: u64) -> PyResult<()> {
    if state.inputs.revision().value() != revision {
        Err(value("stale Figure input revision"))
    } else {
        Ok(())
    }
}

fn parse_range(state: &FigureSessionState, d: &Bound<'_, PyDict>) -> PyResult<Declaration> {
    let members = required(d, "members")?.cast_into::<PyList>()?;
    let mut parsed = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for member in members.iter() {
        let member = member.cast_into::<PyDict>()?;
        let view = view_id(&required(&member, "view")?)?;
        let name: String = required(&member, "coordinate")?.extract()?;
        let (coordinate, index) = coordinate(&name)?;
        if !seen.insert((view, index)) {
            return Err(value("duplicate native range member"));
        }
        match state.inputs.input(view).map_err(value)? {
            Declaration::View(declaration)
                if coordinate != Coordinate::Z || declaration.kind == ViewKind::Scene3d => {}
            _ => return Err(value("invalid native range member")),
        }
        parsed.push(AxisMember { view, coordinate });
    }
    let [low, high]: [f64; 2] = required(d, "current")?.extract()?;
    let scale: String = required(d, "scale")?.extract()?;
    let scale = match scale.as_str() {
        "linear" => Scale::Linear,
        "log" => Scale::log(required(d, "base")?.extract()?).map_err(value)?,
        _ => return Err(value("unsupported native range scale")),
    };
    let declaration = SharedRangeDeclaration {
        members: parsed,
        current: AxisRange::new(low, high).map_err(value)?,
        scale,
        autoscale: required(d, "autoscale")?.extract()?,
        explicit_view: required(d, "explicit_view")?.extract()?,
        margin: required(d, "margin")?.extract()?,
    };
    if !declaration.margin.is_finite() || declaration.margin <= -0.5 {
        return Err(value("invalid native range margin"));
    }
    Ok(Declaration::SharedRange(declaration))
}

pub(crate) fn create_range(
    state: &mut FigureSessionState,
    revision: u64,
    d: &Bound<'_, PyDict>,
) -> PyResult<(u64, u32, u64)> {
    expected(state, revision)?;
    let declaration = parse_range(state, d)?;
    let id = state
        .inputs
        .create_shared(state.inputs.revision(), SharedKind::Range, declaration)
        .map_err(value)?;
    Ok(id_tuple(id.0))
}

pub(crate) fn update_range(
    state: &mut FigureSessionState,
    revision: u64,
    id: (u64, u32, u64),
    d: &Bound<'_, PyDict>,
) -> PyResult<u64> {
    expected(state, revision)?;
    let (owner, slot, generation) = id;
    let id = matplotlib_gx_core::model::figure::ViewId {
        owner,
        slot,
        generation,
    };
    if !matches!(
        state.inputs.input(id).map_err(value)?,
        Declaration::SharedRange(_)
    ) {
        return Err(value("range update requires shared range owner"));
    }
    let declaration = parse_range(state, d)?;
    Ok(state
        .inputs
        .update(
            state.inputs.revision(),
            id,
            Domains::one(Domain::Range),
            declaration,
        )
        .map_err(value)?
        .value())
}

pub(crate) fn update_data(
    state: &mut FigureSessionState,
    revision: u64,
    declarations: &Bound<'_, PyList>,
) -> PyResult<u64> {
    expected(state, revision)?;
    let mut changes: Vec<InputUpdate<Declaration>> = Vec::new();
    // Multiple coordinates of one view form one immutable replacement.
    let mut indices = std::collections::HashMap::new();
    let mut coordinates = std::collections::HashSet::new();
    for item in declarations.iter() {
        let item = item.cast_into::<PyDict>()?;
        let id = view_id(&required(&item, "view")?)?;
        let name: String = required(&item, "coordinate")?.extract()?;
        let (coordinate, axis) = coordinate(&name)?;
        if !coordinates.insert((id, axis)) {
            return Err(value("duplicate view coordinate in input batch"));
        }
        let index = if let Some(&index) = indices.get(&id) {
            index
        } else {
            let Declaration::View(view) = state.inputs.input(id).map_err(value)? else {
                return Err(value("range data requires a view"));
            };
            let index = changes.len();
            changes.push(InputUpdate {
                id,
                changes: Domains::one(Domain::Data),
                input: Declaration::View(view.clone()),
            });
            indices.insert(id, index);
            index
        };
        let Declaration::View(view) = &mut changes[index].input else {
            unreachable!()
        };
        if coordinate == Coordinate::Z && view.kind != ViewKind::Scene3d {
            return Err(value("Z data requires a 3D view"));
        }
        let values = required(&item, "values")?;
        let values: PyReadonlyArray1<'_, f64> = values.extract()?;
        let sticky: Vec<f64> = required(&item, "sticky")?.extract()?;
        view.axes[axis] =
            AxisData::from_values(values.as_array().iter().copied(), Arc::from(sticky));
    }
    Ok(state
        .inputs
        .update_batch(state.inputs.revision(), changes)
        .map_err(value)?
        .value())
}

pub(crate) fn query_range<'py>(
    state: &FigureSessionState,
    py: Python<'py>,
    id: (u64, u32, u64),
) -> PyResult<Bound<'py, PyDict>> {
    let (owner, slot, generation) = id;
    let snapshot = state.inputs.snapshot().map_err(value)?;
    let query = snapshot
        .query_range(SharedOwnerId(matplotlib_gx_core::model::figure::ViewId {
            owner,
            slot,
            generation,
        }))
        .map_err(value)?;
    let result = PyDict::new(py);
    result.set_item("input_revision", query.input_revision.value())?;
    result.set_item(
        "view",
        [query.solution.view.min(), query.solution.view.max()],
    )?;
    result.set_item("changed", query.solution.changed)?;
    result.set_item("nonpositive_log_data", query.solution.nonpositive_log_data)?;
    Ok(result)
}

pub(crate) fn status<'py>(
    state: &FigureSessionState,
    py: Python<'py>,
    id: (u64, u32, u64),
) -> PyResult<Bound<'py, PyDict>> {
    state.ensure_open()?;
    let (owner, slot, generation) = id;
    let id = matplotlib_gx_core::model::figure::ViewId {
        owner,
        slot,
        generation,
    };
    let (revisions, pending) = state.inputs.status(id).map_err(value)?;
    let stamps = PyDict::new(py);
    let dirty = PyList::empty(py);
    for (name, domain) in [
        ("data", Domain::Data),
        ("style", Domain::Style),
        ("range", Domain::Range),
        ("camera", Domain::Camera),
        ("layout", Domain::Layout),
        ("font", Domain::Font),
        ("structure", Domain::Structure),
        ("target", Domain::Target),
    ] {
        stamps.set_item(name, revisions.get(domain))?;
        if pending.contains(domain) {
            dirty.append(name)?;
        }
    }
    let result = PyDict::new(py);
    result.set_item("revisions", stamps)?;
    result.set_item("pending", dirty)?;
    Ok(result)
}
