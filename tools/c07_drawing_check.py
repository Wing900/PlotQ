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


def run_check(wheel, output):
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
    command = [str(expected), "-m", "unittest", "discover", "-s", "tests/python",
               "-p", "test_product_c07_*.py", "-v"]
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
    after = inventory()
    code = result.returncode or int(count < 36 or skipped or not essentials or before != after)
    metadata.update(command=command, returncode=code, test_count=count, skipped=skipped,
                    baseline_unchanged=before == after, baseline_inventory=before,
                    profile="offscreen linear opaque solid Line2D + native axes/text/rect",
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
    args = parser.parse_args()
    return run_check(args.wheel, args.output)


if __name__ == "__main__":
    raise SystemExit(main())
