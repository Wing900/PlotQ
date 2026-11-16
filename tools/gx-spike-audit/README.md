# Spike 自检入口

工具回归：`python -m unittest discover -s tools/gx-spike-audit -p test_audit.py -v`。2026-11-16 已执行5项且通过，使用明确标记的临时模拟证据；不代表 Fill/Marker/Image 实验已经执行。

使用 Python 标准库；从仓库根执行：

```powershell
python tools/gx-spike-audit/audit.py --task fill --manifest output/<run>/handoff.json
```

`fill` 可换为 `marker` / `image`。退出 0 = READY_FOR_REVIEW；1 = 缺项/证据不匹配；2 = Manifest 错误。此脚本检查交接完整性与证据恒定性，无法证明实现正确，也无法阻止伪造结果；主审仍须读日志、看图和抽查复现。

Manifest schema 为 `gx-spike-handoff-v1`，包含：

```json
{
  "schema": "gx-spike-handoff-v1",
  "task": "fill",
  "base_commit": "actual commit",
  "environment": {"adapter": "actual GPU", "backend": "Dx12"},
  "algorithm_versions": ["actual library/version/commit/license"],
  "limitations": ["explicit remaining scope"],
  "source_manifest": [{"path": "repo-relative/source.rs", "sha256": "actual digest"}],
  "todo": {
    "source_review": {"state": "DONE", "evidence": [{"path": "reports/source-review.md", "sha256": "actual digest"}]}
  },
  "commands": [{
    "stage": "cpu-tests", "argv": ["cargo", "test", "--locked"], "cwd": "repo-relative-crate",
    "exit_code": 0, "passed": 5, "failed": 0,
    "source_fingerprint": "calculated fingerprint",
    "started_utc": "actual ISO timestamp", "finished_utc": "actual ISO timestamp",
    "log": {"path": "output/run/cpu.log", "sha256": "actual digest"}
  }],
  "image_summary": {"path": "output/run/images.json", "sha256": "actual digest"},
  "benchmark_summary": {"path": "output/run/bench.json", "sha256": "actual digest"}
}
```

这是结构示例，不能原样交付。完整 TODO Key 见脚本 COMMON 与 SPECIFIC；全部必须 DONE 并关联非空哈希证据。commands 必须覆盖 fmt/check/clippy/cpu-tests/gpu-tests/images/bench。

source_manifest 覆盖候选源码、WGSL、Cargo.lock、测试/实验/比较器及实际编译使用的产品模块；采用仓库相对路径，去重后按 path 排序。Fingerprint = SHA256(UTF8(json.dumps(source_manifest, sort_keys=True, separators=(',', ':'))))。证据在最后源码变化之后重跑。日志/图片/运行报告不加入 source_manifest，避免循环依赖。源码覆盖完整性由主审复核。

image_summary JSON：source_fingerprint、frames、semantic_failures（必须空）、negative_controls_detected（正整数）、comparison_status（PASS 或 REVIEW_REQUIRED）。必须另附 per-frame 输入身份、原始 reference/candidate/diff 和指标；脚本只检汇总，主审抽查原图。

benchmark_summary JSON：source_fingerprint、rounds（>=5）、samples_per_arm_per_round（>=30）、gpu_exclusive=true、raw_samples（文件哈希列表），workloads 下必须有 static/view/style/data，每项各有 baseline/candidate 的 p50_ns、p95_ns。原始 CSV/JSON 每个样本带 round、arm、workload 与端点耗时，汇总必须能复算。

baseline 可以是同输入官方 Agg 或现有正确候选算法，必须明确，禁止不同语义对比。无性能收益仍可完成实验；READY_FOR_REVIEW 不等于准许合入。发现硬错误应返回 INCOMPLETE 并交接，不得伪造 DONE 来满足脚本。
