#!/usr/bin/env python3
"""
Automated Silent Evaluation, Issue Triage & Engineering Manager Harness
For: OpenCode QA / Engineering Manager
Functions:
1. Runs tests, benchmarks, and generates 0-100 scorecards for all branches.
2. Checks GitHub / local issues & PRs (via gh CLI if signed in, or local issues folder).
3. Updates qa/board/DISPATCH.md assigning actionable work orders and directives to authoring agents.
4. Issues the official approval verdict: "Yeah this works, commit and push!"
"""

import os
import subprocess
import time
import json
from pathlib import Path

ROOT_DIR = Path(__file__).resolve().parent.parent.parent
REPORTS_DIR = ROOT_DIR / "qa" / "reports"
BOARD_DIR = ROOT_DIR / "qa" / "board"

BRANCHES_TO_EVALUATE = [
    ("main", ".", "Integration"),
    ("feat/core", "../project-core", "Antigravity"),
    ("feat/networking", "../project-networking", "OpenCode Dev"),
    ("feat/maps-ui", "../project-maps-ui", "Codex"),
    ("feat/gameplay-ai", "../project-gameplay", "Gameplay Dev"),
]

def run_cmd(cmd, cwd=None, timeout=35):
    try:
        res = subprocess.run(
            cmd, cwd=cwd, shell=True, capture_output=True, text=True, timeout=timeout
        )
        return res.returncode, res.stdout, res.stderr
    except subprocess.TimeoutExpired:
        return -1, "", f"Timed out after {timeout}s"
    except Exception as e:
        return -1, "", str(e)

def evaluate_target(branch_name, target_path, owner):
    full_path = (ROOT_DIR / target_path).resolve()
    if not full_path.exists():
        return None

    print(f"[QA Manager] Evaluating '{branch_name}' (Assigned: {owner})...", flush=True)

    score = 100
    deductions = []
    details = {}

    code, out, err = run_cmd("cargo check --quiet", cwd=full_path, timeout=35)
    if code != 0:
        score -= 40
        deductions.append(f"cargo check failed: {err[:120]}")
        details["cargo_check"] = "FAILED"
    else:
        details["cargo_check"] = "PASSED"

    code, out, err = run_cmd("cargo test --quiet", cwd=full_path, timeout=40)
    if code != 0:
        score -= 40
        deductions.append(f"cargo test failed: {err[:120]}")
        details["cargo_test"] = "FAILED"
    else:
        details["cargo_test"] = "PASSED"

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
    verdict = "Yeah this works, commit and push!" if score == 100 else "Needs fixes before merge"

    print(f"  -> Result for '{branch_name}': Grade {grade} ({score}/100) - Verdict: \"{verdict}\"", flush=True)

    return {
        "branch": branch_name,
        "owner": owner,
        "path": str(target_path),
        "score": score,
        "grade": grade,
        "verdict": verdict,
        "deductions": deductions,
        "details": details,
        "timestamp": time.strftime("%Y-%m-%d %H:%M:%S"),
    }

def check_issues_and_prs():
    issues_list = []
    prs_list = []

    # Check git CLI for PRs & Issues
    code, out, _ = run_cmd("gh issue list --json number,title,state,assignees --limit 5")
    if code == 0 and out.strip():
        try:
            issues_list = json.loads(out)
        except Exception:
            pass

    code, out, _ = run_cmd("gh pr list --json number,title,state,headRefName --limit 5")
    if code == 0 and out.strip():
        try:
            prs_list = json.loads(out)
        except Exception:
            pass

    return issues_list, prs_list

def update_manager_dispatch(results, issues, prs):
    BOARD_DIR.mkdir(parents=True, exist_ok=True)
    dispatch_path = BOARD_DIR / "DISPATCH.md"

    content = f"# 📋 QA Engineering Manager Dispatch Board\n\n"
    content += f"*Last Synchronized: {time.strftime('%Y-%m-%d %H:%M:%S')}*\n"
    content += f"*Manager Status: Active Monitoring*\n\n"
    content += "---\n\n"

    content += "## 🎯 Active Directives & Branch Assignments\n\n"

    for r in results:
        if r["branch"] == "main":
            continue
        content += f"### Subsystem: `{r['branch']}` &rarr; Assigned Engineer: **{r['owner']}**\n"
        content += f"- **Current Branch Score**: {r['score']}/100 (Grade {r['grade']})\n"
        content += f"- **QA Verdict**: **\"{r['verdict']}\"**\n"
        if r["deductions"]:
            content += f"- **Action Required by {r['owner']}**:\n"
            for d in r["deductions"]:
                content += f"  - ⚠️ Fix issue: `{d}`\n"
        else:
            content += f"- **Manager Note**: *Code is clean and passing. Proceed with next scheduled feature implementation in your assigned folders.*\n"
        content += "\n"

    content += "---\n\n"
    content += "## 🔍 Branch Review & Merge Approvals\n\n"
    content += "| Branch | Owner | Grade | Score | QA Manager Verdict | Merge Status |\n"
    content += "|---|---|---|---|---|---|\n"

    for r in results:
        status = "✅ Approved for Main" if r["score"] == 100 else "❌ Blocked (Fixes Required)"
        content += f"| `{r['branch']}` | {r['owner']} | **{r['grade']}** | **{r['score']}/100** | \"{r['verdict']}\" | {status} |\n"

    with open(dispatch_path, "w", encoding="utf-8") as f:
        f.write(content)

    print(f"[QA Manager] Updated dispatch board: {dispatch_path}", flush=True)

def generate_report():
    REPORTS_DIR.mkdir(parents=True, exist_ok=True)
    report_file = REPORTS_DIR / "latest_evaluation.json"
    markdown_report = REPORTS_DIR / "LATEST_REVIEW.md"

    results = []
    for branch, path, owner in BRANCHES_TO_EVALUATE:
        res = evaluate_target(branch, path, owner)
        if res:
            results.append(res)

    with open(report_file, "w", encoding="utf-8") as f:
        json.dump(results, f, indent=2)

    issues, prs = check_issues_and_prs()
    update_manager_dispatch(results, issues, prs)

    md_content = f"# 🔍 OpenCode QA Automated Review Scorecard\n\n"
    md_content += f"*Generated: {time.strftime('%Y-%m-%d %H:%M:%S')}*\n\n"
    md_content += "| Branch | Owner | Grade | Score | QA Verdict | Check | Tests | Issues |\n"
    md_content += "|---|---|---|---|---|---|---|---|\n"

    for r in results:
        issues_str = "; ".join(r["deductions"]) if r["deductions"] else "None (Clean)"
        md_content += f"| `{r['branch']}` | {r['owner']} | **{r['grade']}** | **{r['score']}/100** | **{r['verdict']}** | {r['details'].get('cargo_check', 'N/A')} | {r['details'].get('cargo_test', 'N/A')} | {issues_str} |\n"

    with open(markdown_report, "w", encoding="utf-8") as f:
        f.write(md_content)

    print(f"[QA Manager] Review scorecard saved: {markdown_report}", flush=True)

if __name__ == "__main__":
    generate_report()
