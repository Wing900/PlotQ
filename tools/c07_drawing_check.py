"""Run native/GPU drawing contracts from a validated isolated wheel, no install."""
import argparse
import importlib.metadata
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tools.c07_binding_check import ROOT, unpack_wheel


def inventory():
    return sorted((d.metadata["Name"], d.version) for d in importlib.metadata.distributions())


def run_check(wheel, output, *, scatter=False, bars=False, images=False, fills=False, two_d=False):
    if sum((scatter, bars, images, fills, two_d)) > 1:
        raise ValueError('select one product catalog')
    expected = ROOT / ".venv-baseline/Scripts/python.exe"
    if Path(sys.executable).resolve() != expected.resolve():
        raise RuntimeError("use the isolated baseline interpreter")
    before = inventory()
    metadata = unpack_wheel(wheel, output)
    output = Path(output).resolve()
    env = os.environ.copy()
    env.update(PYTHONPATH=metadata["artifact"], PYTHONNOUSERSITE="1",
               MPLCONFIGDIR=str(output / "mplconfig"),
               MPLBACKEND="module://matplotlib_gx.frontend.backend")
    pattern = ('test_2d_c07_*.py' if two_d else
               'test_fill_between_c07_*.py' if fills else
               'test_imshow_c07_*.py' if images else
               'test_bar_c07_*.py' if bars else
               'test_scatter_c07_*.py' if scatter else 'test_product_c07_*.py')
    command = [str(expected), "-m", "unittest", "discover", "-s", "tests/python",
               "-p", pattern, "-v"]
    result = subprocess.run(command, cwd=ROOT, env=env, capture_output=True, text=True, timeout=180)
    log = result.stdout + result.stderr
    (output / "product-tests.txt").write_text(log, encoding="utf-8")
    count = re.search(r"^Ran (\d+) tests? in ", result.stderr, re.MULTILINE)
    count = int(count.group(1)) if count else 0
    skipped = "... skipped " in log or "skipped=" in log
    essentials = all(f"{name} " in log for name in (
        "test_standard_plot_update_draw_readback_and_close",
        "test_owner_close_and_target_generations",
        "test_explicit_configuration_metrics_and_detached_readback",
        "test_few_labels_long_text_and_changed_content_do_not_hit_fixed_capacity",
        "test_hidden_bad_line_and_unsupported_content_are_not_validated",
        "test_hide_show_preserves_native_identity_without_another_coordinate_copy",
        "test_animated_line_omitted_and_invisible_figure_submits_nothing",
        "test_bad_data_preserves_pixels_and_resize_error_invalidates_old_target",
        "test_remove_clear_close_drop_runtime_references_and_emit_close_once",
        "test_close_callback_exception_still_releases_resources",
        "test_draw_callback_exception_commits_pixels_but_does_not_poison_guard",
        "test_color_update_clipping_and_no_line",
        "test_empty_singleton_nonfinite_breaks_and_zero_width",
        "test_point_width_scales_once_with_dpi_and_geometry_obeys_reverse_limits",
        "test_quarter_turn_text_ink_occupies_official_layout_box",
        "test_default_title_and_axis_label_regions_have_ink",
        "test_repeated_draws_do_not_read_back_and_idle_callback_does_not_reenter",
        "test_sharex_sharey_sixteen_mode_matrix",
        "test_initial_shared_autoscale_unions_distinct_sibling_data",
        "test_mosaic_and_boolean_sharing_aliases",
        "test_shared_relim_update_remove_and_readd_axes",
        "test_gridspec_viewports_clipping_and_resize_dpi",
        "test_overlapping_axes_order_is_axes_then_child_zorder",
        "test_twinx_twiny_limits_transforms_and_hidden_patch",
        "test_locator_and_equal_aspect_use_official_active_box",
        "test_bad_sibling_rolls_back_frame_and_recovers",
        "test_nested_axes_rejected_explicitly_and_hidden_nested_axes_ignored",
        "test_two_multiaxes_figures_are_independent_during_resize_and_close",
        "test_shared_equal_aspect_boxes_and_offcanvas_viewport"))
    if scatter:
        required = (
            'test_official_scatter_draw_stable_and_updates',
            'test_mixed_order_square_clip_and_alpha',
            'test_shared_reversed_multiaxes_and_resize',
            'test_visibility_remove_empty_clear_and_close',
            'test_bad_profile_preserves_pixels_and_retry',
            'test_native_authority_cannot_be_swapped_or_closed',
            'test_rectangular_clip_and_size_scales_once',
            'test_unsupported_colors_masks_and_antialias_refuse',
            'test_missing_foreign_duplicate_native_authority_preserves_frame',
        )
        essentials = all(f'(test_scatter_c07_product.ScatterContracts.{name}) ... ok' in log
                         for name in required)
    if bars:
        required_bars = (
            'test_official_bar_container_pixels_and_setters',
            'test_barh_negative_dimensions_and_stacking',
            'test_order_clipping_and_uniform_alpha',
            'test_hidden_remove_clear_reversed_shared_and_resize',
            'test_refusal_preserves_pixels_and_recovers',
            'test_official_autoscale_zero_dimensions_and_hidden_invalid_patch',
            'test_centered_miter_border_corners_alpha_and_hollow',
            'test_border_width_dpi_negative_bounds_and_updates',
            'test_border_refusal_rollback_hidden_and_recovery',
        )
        essentials = all(f'(test_bar_c07_product.BarContracts.{name}) ... ok' in log
                         for name in required_bars)
    required_images = (
        'test_official_rgb_stable_and_set_data',
        'test_scalar_colormap_clim_and_no_matrix_recopy',
        'test_origin_extent_reversed_axes_and_nearest_centers',
        'test_mixed_order_rgba_and_artist_alpha',
        'test_shared_axes_resize_and_view_only_upload',
        'test_hidden_remove_clear_close',
        'test_refusal_preserves_pixels_and_correction_matches_cold',
        'test_float_rgb_and_masked_rgb_rejected',
        'test_scalar_mask_uses_bad_color_and_stable_frame_reuses_matrix',
        'test_missing_foreign_closed_and_duplicate_image_authority',
        'test_noninteger_texel_centers_and_rectangular_clip',
        'test_lut_under_over_clip_and_resize_failure',
        'test_custom_color_mapping_rejected',
    )
    if images:
        essentials = all(f'(test_imshow_c07_product.ImshowContracts.{name}) ... ok' in log for name in required_images)
    required_fills = (
        'test_standard_return_pixels_stable_data_and_style',
        'test_where_regions_step_and_fill_betweenx',
        'test_order_alpha_shared_reverse_and_resize',
        'test_hidden_remove_empty_clear_and_close',
        'test_refusal_rollback_and_corrected_retry',
        'test_owned_boundary_conflict_bad_paths_and_authority',
        'test_image_scatter_text_interleave_and_clip',
        'test_interpolated_where_and_data_shape_boundaries',
    )
    if fills:
        essentials = all(f'(test_fill_between_c07_product.FillBetweenContracts.{name}) ... ok' in log for name in required_fills)
    required_2d = (
        'test_line_markers_official_returns_updates_and_residency',
        'test_step_markers_original_vertices_markevery_and_gaps',
        'test_marker_sampling_reverse_resize_hidden_and_rollback',
        'test_polygon_fill_boundary_update_and_pathpatch',
        'test_linecollection_errorbar_and_set_segments',
        'test_hist_stem_and_stackplot_standard_containers',
        'test_boxplot_and_mixed_gallery_clear_close',
        'test_standard_dashes_scaling_updates_and_no_coordinate_recopy',
        'test_line_alpha_and_markerstyle_transform_refusal',
        'test_vector_scatter_colors_sizes_cmap_and_residency',
        'test_vector_scatter_order_mask_and_invalid_style_retry',
        'test_stairs_and_polycollection_updates',
        'test_initial_masked_scatter_omits_matching_sizes_and_colors',
        'test_owned_point_styles_dtype_strides_atomic_and_budget',
        'test_path_rejection_preserves_pixels_and_recovers',
        'test_closed_polygon_first_corner_miter_and_hollow',
    )
    if two_d:
        essentials = all(f'(test_2d_c07_product.TwoDContracts.{name}) ... ok' in log for name in required_2d)
    boundary_code = 0
    boundary_count = 0
    if images:
        boundary_command = [str(expected), '-m', 'unittest', 'discover', '-s', 'tests/python',
                            '-p', 'test_image_c07_boundary.py', '-v']
        env['GX_BINDING_ARTIFACT'] = metadata['artifact']
        boundary = subprocess.run(boundary_command, cwd=ROOT, env=env, capture_output=True, text=True, timeout=180)
        boundary_log = boundary.stdout + boundary.stderr
        (output / 'image-boundary-tests.txt').write_text(boundary_log, encoding='utf-8')
        boundary_required = (
            'test_owned_strides_and_detached_snapshot',
            'test_revision_budget_and_permanent_close',
            'test_dtype_mask_shape_and_nonfinite_refused',
            'test_straight_rgba_is_owned_and_premultiplied_once',
            'test_style_noop_and_lut_changes_do_not_accept_matrix',
            'test_invalid_style_and_resize_are_atomic',
            'test_image_native_module_is_extracted_binary',
        )
        boundary_match = re.search(r'^Ran (\d+) tests? in ', boundary.stderr, re.MULTILINE)
        boundary_count = int(boundary_match.group(1)) if boundary_match else 0
        boundary_code = boundary.returncode or int(boundary_count != len(boundary_required) or
            '... skipped ' in boundary_log or 'skipped=' in boundary_log or
            not all(f'(test_image_c07_boundary.ImageBoundary.{name}) ... ok' in boundary_log for name in boundary_required))
        print(boundary_log, end='')
    after = inventory()
    minimum = len(required_2d) if two_d else 8 if fills else len(required_images) if images else 9 if bars else 9 if scatter else 36
    code = result.returncode or boundary_code or int(count < minimum or skipped or not essentials or before != after)
    metadata.update(command=command, returncode=code, image_boundary_test_count=boundary_count, test_count=count, skipped=skipped,
                    baseline_unchanged=before == after, baseline_inventory=before,
                    profile=('offscreen integrated common 2D linear paths, markers, vector scatter and containers' if two_d else
                             'offscreen simple uniform FillBetweenPolyCollection with solid borders' if fills else
                             'offscreen nearest scalar Normalize/LUT and uint8 RGB/RGBA AxesImage' if images else
                             'offscreen axis-aligned filled Rectangle/bar/barh' if bars else
                             'offscreen circle/square uniform scalar PathCollection' if scatter else
                             'offscreen linear opaque solid Line2D + native axes/text/rect'),
                    required_2d_tests=list(required_2d) if two_d else [],
                    required_scatter_tests=list(required) if scatter else [],
                    required_image_tests=list(required_images) if images else [],
                    required_fill_tests=list(required_fills) if fills else [],
                    required_bar_tests=list(required_bars) if bars else [],
                    product_backend="module://matplotlib_gx.frontend.backend",
                    source_commit=subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                    source_status=subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT, text=True).splitlines())
    (output / "evidence.json").write_text(json.dumps(metadata, ensure_ascii=False, indent=2, allow_nan=False)+"\n", encoding="utf-8")
    print(log, end="")
    print(f"Evidence: {output / 'evidence.json'}")
    return code


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wheel", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    group = parser.add_mutually_exclusive_group()
    group.add_argument('--scatter', action='store_true', help='require the optional scatter product catalog')
    group.add_argument('--bars', action='store_true', help='require rectangular bar product catalog')
    group.add_argument('--images', action='store_true', help='require standard imshow product catalog')
    group.add_argument('--fills', action='store_true', help='require standard fill_between product catalog')
    group.add_argument('--two-d', action='store_true', help='require integrated common 2D families and vector style catalog')
    args = parser.parse_args()
    return run_check(args.wheel, args.output, scatter=args.scatter, bars=args.bars, images=args.images, fills=args.fills, two_d=args.two_d)


if __name__ == "__main__":
    raise SystemExit(main())
