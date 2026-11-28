#!/usr/bin/env python3
"""
Overnight Continuous Multi-Agent Automation Daemon
- Keeps the QA Manager, Auto-Merge, and evaluation test loops running non-stop.
- Cycles through all agent branches, evaluates pull requests, updates dispatch orders,
  and automatically merges passing work into main while the user sleeps.
"""

import os
import subprocess
import time
import sys
from pathlib import Path

ROOT_DIR = Path(__file__).resolve().parent

def log(msg):
    print(f"[{time.strftime('%Y-%m-%d %H:%M:%S')}] [OVERNIGHT DAEMON] {msg}", flush=True)

def run_cmd(cmd, cwd=None, timeout=60):
    try:
        res = subprocess.run(cmd, cwd=cwd, shell=True, capture_output=True, text=True, timeout=timeout)
        return res.returncode, res.stdout, res.stderr
    except Exception as e:
        return -1, "", str(e)

def cycle_loop():
    log("Running QA Manager evaluation cycle...")
    run_cmd("python tools/evaluator/evaluator.py", cwd=ROOT_DIR)

    log("Checking auto-merge status across all worktrees...")
    # Check if any branch has new passing commits to merge into main
    branches = [
        ("feat/core", "../project-core"),
        ("feat/networking", "../project-networking"),
        ("feat/maps-ui", "../project-maps-ui"),
        ("feat/gameplay-ai", "../project-gameplay"),
    ]

    for branch, path in branches:
        # Check diff against main
        code, out, _ = run_cmd("git rev-parse main", cwd=ROOT_DIR)
        main_rev = out.strip()
        code, out, _ = run_cmd(f"git rev-parse {branch}", cwd=ROOT_DIR)
        branch_rev = out.strip()

        if branch_rev and branch_rev != main_rev:
            # Check merge base
            code, out, _ = run_cmd(f"git merge-base main {branch}", cwd=ROOT_DIR)
            base_rev = out.strip()
            if base_rev != branch_rev:
                log(f"New commits found on {branch}! Verifying tests in {path}...")
                worktree_full = (ROOT_DIR / path).resolve()
                if worktree_full.exists():
                    c_code, _, _ = run_cmd("cargo check --quiet", cwd=worktree_full)
                    t_code, _, _ = run_cmd("cargo test --quiet", cwd=worktree_full)
                    if c_code == 0 and t_code == 0:
                        log(f"Branch {branch} passed all tests! Auto-merging into main...")
                        m_code, m_out, _ = run_cmd(f"git merge {branch} --no-ff -m \"auto-merge: integrate verified {branch} from overnight cycle\"", cwd=ROOT_DIR)
                        if m_code == 0:
                            log(f"Successfully merged {branch} into main!")
                        else:
                            run_cmd("git merge --abort", cwd=ROOT_DIR)

def main():
    log("FunnyGameEngine Overnight Autonomous Runner Active.")
    log("Sleep well! The AI agents are operating continuously.")

    iteration = 1
    while True:
        try:
            log(f"--- Starting Overnight Cycle #{iteration} ---")
            cycle_loop()
        except Exception as e:
            log(f"Cycle encountered exception: {e}")

        iteration += 1
        time.sleep(15)

if __name__ == "__main__":
    main()
