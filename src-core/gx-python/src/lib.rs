//! Private Python bridge for owned GX lines and optional offscreen rendering.
//!
//! The `render` feature exposes the explicitly configured FigureRenderer ABI.

use pyo3::prelude::*;

#[cfg(feature = "text")]
mod axis_layout_protocol;
mod range_setter_protocol;
mod aspect_protocol;
mod scale_protocol;
mod axis_protocol;
mod locator_protocol;
mod autoscale_protocol;
mod axis_tick_protocol;
#[cfg(feature = "text")]
mod text_authority;
#[cfg(feature = "text")]
mod text_layout_options;
#[cfg(feature = "text")]
mod text_composition_protocol;
#[cfg(feature = "text")]
mod text_layout_protocol;
#[cfg(feature = "text")]
mod text_scientific_protocol;
#[cfg(feature = "text")]
mod text_wrapping_protocol;
mod bindings;
mod camera_protocol;
mod navigation_protocol;
mod color_mapping;
mod color_table;
#[cfg(feature = "render")]
mod collections;
#[cfg(feature = "render")]
mod composition;
#[cfg(feature = "render")]
mod composition_scene;
mod figure_inputs;
mod figure_session;
#[cfg(feature = "render")]
mod fills;
#[cfg(feature = "render")]
mod images;
mod protocol;
mod ticker_protocol;
mod ticker_locator;
mod formatter_protocol;
mod date_protocol;
mod scene_geometry;
mod path_geometry;
mod path_outline;
mod affine_geometry;
mod numeric_object;
mod date_locale_protocol;
mod numeric_storage;
mod numeric_assignment;
mod numeric_array;
mod numeric_objects;
mod numeric_operations;
mod numeric_logarithm;
mod numeric_masks;
mod numeric_copy;
#[cfg(feature = "render")]
mod render_decorations;
#[cfg(feature = "render")]
mod render_frame;
#[cfg(feature = "render")]
mod render_labels;
#[cfg(feature = "render")]
mod render_text;
#[cfg(feature = "render")]
mod rendering;
#[cfg(feature = "render")]
mod scene3d;
#[cfg(feature = "render")]
mod scene3d_decorations;
#[doc(hidden)]
pub mod store;
#[cfg(feature = "window")]
mod window;

/// Initialize dependencies before rust-numpy can enter its lazy C-API path.
#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.py().import("numpy")?;
    module.add_function(wrap_pyfunction!(affine_geometry::affine_transform, module)?)?;
    module.add_function(wrap_pyfunction!(
        affine_geometry::rotation::affine_rotation_coefficient,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        affine_geometry::rotation::affine_rotate_matrix,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(numeric_masks::numeric_all_predicate, module)?)?;
    module.add_function(wrap_pyfunction!(numeric_masks::numeric_all_positive_finite, module)?)?;
    module.add_function(wrap_pyfunction!(path_outline::path_edge_changes, module)?)?;
    module.add_function(wrap_pyfunction!(path_outline::path_outline_ring, module)?)?;
    module.add_function(wrap_pyfunction!(path_outline::path_midpoint_step, module)?)?;
    module.add_function(wrap_pyfunction!(path_outline::path_outline_seam, module)?)?;
    module.add_function(wrap_pyfunction!(path_geometry::path_requires_coded, module)?)?;
    module.add_function(wrap_pyfunction!(path_geometry::path_linear_closed, module)?)?;
    module.add_class::<scene_geometry::SceneCoordinateColumn>()?;
    module.add_function(wrap_pyfunction!(scene_geometry::scene_coordinate_column,module)?)?;
    module.add_function(wrap_pyfunction!(scene_geometry::scene_mask_clear,module)?)?;
    module.add_function(wrap_pyfunction!(scene_geometry::scene_coordinates,module)?)?;
    module.add_function(wrap_pyfunction!(scene_geometry::scene_surface_geometry,module)?)?;
    module.add_function(wrap_pyfunction!(numeric_assignment::numeric_assign_integer, module)?)?;
    module.add_function(wrap_pyfunction!(numeric_logarithm::numeric_log_masks, module)?)?;
    module.add_function(wrap_pyfunction!(numeric_masks::numeric_mask, module)?)?;
    module.add_function(wrap_pyfunction!(numeric_masks::numeric_masked_integer, module)?)?;
    module.add_function(wrap_pyfunction!(numeric_copy::numeric_copy, module)?)?;
    module.add_function(wrap_pyfunction!(numeric_operations::numeric_unary, module)?)?;
    module.add_function(wrap_pyfunction!(numeric_operations::numeric_binary, module)?)?;
    module.add_function(wrap_pyfunction!(numeric_operations::scalar::numeric_scalar_binary, module)?)?;
    module.add_function(wrap_pyfunction!(numeric_operations::builtin::numeric_builtin_binary, module)?)?;
    module.add_function(wrap_pyfunction!(numeric_operations::numeric_weak_operand, module)?)?;
    module.add_function(wrap_pyfunction!(numeric_operations::numeric_cast, module)?)?;
    module.add_class::<bindings::LineSession>()?;
    module.add_class::<color_mapping::ScalarMapping>()?;
    module.add_class::<color_table::ColorTable>()?;
    module.add_class::<date_protocol::NativeDateInputs>()?;
    module.add_class::<date_locale_protocol::NativeDateLocale>()?;
    module.add_class::<figure_session::NativeFigureSession>()?;
    module.add_function(wrap_pyfunction!(ticker_protocol::ticker_query, module)?)?;
    #[cfg(feature = "text")]
    module.add_function(wrap_pyfunction!(text_wrapping_protocol::text_wrap_geometry,module)?)?;
    #[cfg(feature = "render")]
    module.add_class::<collections::CollectionSession>()?;
    #[cfg(feature = "render")]
    module.add_class::<rendering::FigureRenderer>()?;
    #[cfg(feature = "window")]
    {
        module.add_class::<window::WindowHost>()?;
        module.add_class::<window::NativeWindow>()?;
    }
    #[cfg(feature = "render")]
    module.add_class::<images::ImageSession>()?;
    #[cfg(feature = "render")]
    module.add("ImageProfileError", module.py().get_type::<images::ImageProfileError>())?;
    #[cfg(feature = "render")]
    module.add_class::<fills::FillSession>()?;
    #[cfg(feature = "render")]
    module.add_class::<fills::render_paths::RenderPath>()?;
    #[cfg(feature = "render")]
    module.add_class::<fills::render_grid::RenderGrid>()?;
    Ok(())
}
