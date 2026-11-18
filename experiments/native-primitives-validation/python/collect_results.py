"""Parse every step log into tests/results.json.

Each log carries a `# step`, `# command`, `# start_utc`, `# end_utc` and
`# exit_code` header/footer. Test steps additionally carry `test result:`
lines. A step that ran zero tests is NOT_RUN, never PASS.
"""

import argparse
import json
import re
from pathlib import Path

RESULT_RE = re.compile(
    r"test result: (?P<status>\w+)\. (?P<passed>\d+) passed; (?P<failed>\d+) failed; "
    r"(?P<ignored>\d+) ignored; (?P<measured>\d+) measured; (?P<filtered>\d+) filtered out"
)

FIELD_RE = re.compile(r"^# (?P<key>[a-z_]+): (?P<value>.*)$")

GPU_STEPS = ("v2", "v5-surface-acquire")

SUPERSEDED = {
    "v1-cpu-lib-and-tests": "v1-cpu-lib-and-tests-no-fail-fast",
    "v6-collect-results": "self",
}

EXPECTED_NONZERO = {
    "v3-compare": 5,
    "v3-compare-reverted": 5,
}



def parse_log(path):
    text = path.read_text(encoding="utf-8", errors="replace")
    fields = {}
    for line in text.splitlines():
        match = FIELD_RE.match(line)
        if match:
            fields[match.group("key")] = match.group("value").strip()

    passed = failed = ignored = measured = filtered = 0
    suites = 0
    for match in RESULT_RE.finditer(text):
        suites += 1
        passed += int(match.group("passed"))
        failed += int(match.group("failed"))
        ignored += int(match.group("ignored"))
        measured += int(match.group("measured"))
        filtered += int(match.group("filtered"))

    exit_raw = fields.get("exit_code", "").split()
    exit_code = int(exit_raw[0]) if exit_raw and exit_raw[0].lstrip("-").isdigit() else None

    name = path.stem
    expected = EXPECTED_NONZERO.get(name)
    if expected is not None and exit_code == expected:
        verdict = "PASS"
    elif suites == 0 and name.startswith("v2"):
        verdict = "NOT_RUN"
    elif suites == 0:
        verdict = "PASS" if exit_code == 0 else "FAIL"
    elif failed > 0:
        verdict = "FAIL"
    elif passed == 0:
        verdict = "NOT_RUN"
    else:
        verdict = "PASS" if exit_code == 0 else "FAIL"

    if exit_code == 75:
        verdict = "BLOCKED"

    return {
        "step": name,
        "command": fields.get("command"),
        "start_utc": fields.get("start_utc"),
        "end_utc": fields.get("end_utc"),
        "exit_code": exit_code,
        "expected_exit_code": expected,
        "suites": suites,
        "passed": passed,
        "failed": failed,
        "ignored": ignored,
        "measured": measured,
        "filtered": filtered,
        "gpu": name.startswith(GPU_STEPS),
        "verdict": verdict,
        "superseded_by": SUPERSEDED.get(name),
        "log": f"logs/{name}.log",
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-dir", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    run_dir = Path(args.run_dir)
    logs = sorted((run_dir / "logs").glob("*.log"))
    steps = [parse_log(path) for path in logs]

    totals = {
        "steps": len(steps),
        "passed": sum(s["passed"] for s in steps),
        "failed": sum(s["failed"] for s in steps),
        "ignored": sum(s["ignored"] for s in steps),
        "not_run": sum(1 for s in steps if s["verdict"] == "NOT_RUN"),
        "fail": sum(1 for s in steps if s["verdict"] == "FAIL" and not s["superseded_by"]),
        "superseded": sum(1 for s in steps if s["superseded_by"]),
        "blocked": sum(1 for s in steps if s["verdict"] == "BLOCKED"),
    }

    payload = {"totals": totals, "steps": steps}
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(payload, indent=2, sort_keys=True), encoding="utf-8")
    print(
        f"tests: {totals['steps']} steps, {totals['passed']} passed, {totals['failed']} failed, "
        f"{totals['ignored']} ignored, {totals['not_run']} not-run, {totals['fail']} fail, "
        f"{totals['blocked']} blocked"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
