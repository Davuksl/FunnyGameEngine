#!/usr/bin/env python3
"""
Automated Silent Evaluation & Testing Harness for OpenCode QA
Runs quick checks and tests on engine worktrees, writes scorecard to qa/reports/.
"""

import os
import subprocess
import time
import json
from pathlib import Path

ROOT_DIR = Path(__file__).resolve().parent.parent.parent
REPORTS_DIR = ROOT_DIR / "qa" / "reports"

BRANCHES_TO_EVALUATE = [
    ("main", "."),
    ("feat/core", "../project-core"),
    ("feat/networking", "../project-networking"),
    ("feat/maps-ui", "../project-maps-ui"),
    ("feat/gameplay-ai", "../project-gameplay"),
]

def run_cmd(cmd, cwd=None, timeout=30):
    try:
        res = subprocess.run(
            cmd, cwd=cwd, shell=True, capture_output=True, text=True, timeout=timeout
        )
        return res.returncode, res.stdout, res.stderr
    except subprocess.TimeoutExpired:
        return -1, "", f"Timed out after {timeout}s"
    except Exception as e:
        return -1, "", str(e)

def evaluate_target(branch_name, target_path):
    full_path = (ROOT_DIR / target_path).resolve()
    if not full_path.exists():
        return None

    print(f"[OpenCode QA] Evaluating '{branch_name}' in {target_path}...", flush=True)

    score = 100
    deductions = []
    details = {}

    # 1. Cargo check verification (40 points)
    code, out, err = run_cmd("cargo check --quiet", cwd=full_path, timeout=35)
    if code != 0:
        score -= 40
        deductions.append(f"cargo check failed: {err[:120]}")
        details["cargo_check"] = "FAILED"
    else:
        details["cargo_check"] = "PASSED"

    # 2. Cargo test verification (40 points)
    code, out, err = run_cmd("cargo test --quiet", cwd=full_path, timeout=40)
    if code != 0:
        score -= 40
        deductions.append(f"cargo test failed: {err[:120]}")
        details["cargo_test"] = "FAILED"
    else:
        details["cargo_test"] = "PASSED"

    # 3. Code quality & tests check (20 points)
    has_tests = False
    for r, d, f in os.walk(full_path / "src"):
        for file in f:
            if file.endswith(".rs"):
                try:
                    content = (Path(r) / file).read_text(encoding="utf-8", errors="ignore")
                    if "#[test]" in content:
                        has_tests = True
                        break
                except Exception:
                    pass
        if has_tests:
            break

    if not has_tests:
        score -= 10
        deductions.append("No unit tests detected in source files")
        details["test_coverage"] = "MISSING"
    else:
        details["test_coverage"] = "PRESENT"

    score = max(0, min(100, score))
    grade = "S" if score >= 95 else "A" if score >= 85 else "B" if score >= 75 else "C" if score >= 60 else "F"
    verdict = "Yeah this works, commit and push!" if score == 100 else "Needs fixes before Gabe Newell sees it"

    print(f"  -> Result for '{branch_name}': Grade {grade} ({score}/100) - Verdict: \"{verdict}\"", flush=True)

    return {
        "branch": branch_name,
        "path": str(target_path),
        "score": score,
        "grade": grade,
        "verdict": verdict,
        "deductions": deductions,
        "details": details,
        "timestamp": time.strftime("%Y-%m-%d %H:%M:%S"),
    }

def generate_report():
    REPORTS_DIR.mkdir(parents=True, exist_ok=True)
    report_file = REPORTS_DIR / "latest_evaluation.json"
    markdown_report = REPORTS_DIR / "LATEST_REVIEW.md"

    results = []
    for branch, path in BRANCHES_TO_EVALUATE:
        res = evaluate_target(branch, path)
        if res:
            results.append(res)

    with open(report_file, "w", encoding="utf-8") as f:
        json.dump(results, f, indent=2)

    # Markdown scorecard
    md_content = f"# 🔍 OpenCode QA Automated Review Scorecard\n\n"
    md_content += f"*Generated: {time.strftime('%Y-%m-%d %H:%M:%S')}*\n\n"
    md_content += "| Branch | Grade | Score | QA Verdict | Check | Tests | Issues |\n"
    md_content += "|---|---|---|---|---|---|---|\n"

    for r in results:
        issues_str = "; ".join(r["deductions"]) if r["deductions"] else "None (Clean)"
        md_content += f"| `{r['branch']}` | **{r['grade']}** | **{r['score']}/100** | **{r.get('verdict', 'N/A')}** | {r['details'].get('cargo_check', 'N/A')} | {r['details'].get('cargo_test', 'N/A')} | {issues_str} |\n"

    with open(markdown_report, "w", encoding="utf-8") as f:
        f.write(md_content)

    print(f"[OpenCode QA] Evaluation completed! Scorecard saved: {markdown_report}", flush=True)

if __name__ == "__main__":
    generate_report()
