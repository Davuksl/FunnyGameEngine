#!/usr/bin/env python3
"""
Autonomous Multi-Agent Worktree Auto-Merge Daemon
Watches feature branches ('feat/core', 'feat/networking', 'feat/maps-ui'),
runs test verification, and safely merges passing branches into 'main'.
"""

import os
import subprocess
import time
import sys

BRANCHES = [
    ("feat/core", "../project-core", ["src/core", "src/physics"]),
    ("feat/networking", "../project-networking", ["src/network", "src/audio"]),
    ("feat/maps-ui", "../project-maps-ui", ["src/maps", "src/ui"]),
]

POLL_INTERVAL = 10  # seconds

def run_cmd(cmd, cwd=None):
    res = subprocess.run(cmd, cwd=cwd, shell=True, capture_output=True, text=True)
    return res.returncode, res.stdout, res.stderr

def log(msg):
    print(f"[{time.strftime('%Y-%m-%d %H:%M:%S')}] {msg}", flush=True)

def verify_branch(worktree_path):
    if not os.path.exists(worktree_path):
        return False, "Worktree path does not exist"
    
    log(f"Running 'cargo check' in {worktree_path}...")
    code, out, err = run_cmd("cargo check --all-targets", cwd=worktree_path)
    if code != 0:
        return False, f"cargo check failed:\n{err or out}"

    log(f"Running 'cargo test' in {worktree_path}...")
    code, out, err = run_cmd("cargo test", cwd=worktree_path)
    if code != 0:
        return False, f"cargo test failed:\n{err or out}"

    return True, "All tests passed successfully!"

def check_branch_diff(branch):
    code, out, _ = run_cmd(f"git rev-parse main")
    main_rev = out.strip()
    code, out, _ = run_cmd(f"git rev-parse {branch}")
    branch_rev = out.strip()

    if not branch_rev or main_rev == branch_rev:
        return False

    code, out, _ = run_cmd(f"git merge-base main {branch}")
    base_rev = out.strip()
    return base_rev != branch_rev

CREATIVE_MERGE_MESSAGES = {
    "feat/core": [
        "merge(core): Antigravity successfully bent the laws of physics and shaders without crashing reality",
        "merge(core): integration verified; quantum tunneling in ragdolls reduced by 99%",
        "merge(core): shiny new render passes approved; raytraced photons now bouncing respectfully",
    ],
    "feat/networking": [
        "merge(networking): OpenCode dev synced the bytes; remote ragdolls now dance in harmony",
        "merge(networking): UDP packets successfully taught to find their way home without dropping packets",
        "merge(audio): 3D sound waves approved; bone-crunch impacts sound gloriously crispy",
    ],
    "feat/maps-ui": [
        "merge(maps-ui): Codex remodeled the playground; GM Construct is looking cozy and stylish",
        "merge(ui): transform gizmos merged; developers can now drag cubes into the sky with dignity",
        "merge(maps): prop presets added; pyramids of wooden crates ready for immediate detonation",
    ],
    "feat/gameplay-ai": [
        "merge(gameplay): bot AI achieved rudimentary consciousness and decided to jump off the ramp",
        "merge(gameplay): scripted sequences and animation transitions validated 100%",
    ],
}

def get_creative_commit_message(branch):
    import random
    msgs = CREATIVE_MERGE_MESSAGES.get(branch, ["auto-merge: integrated passing verified branch into main"])
    return random.choice(msgs)

def merge_branch(branch, worktree_path):
    log(f"Attempting merge of {branch} into main...")
    
    # Ensure working tree clean
    code, out, _ = run_cmd("git status --porcelain")
    if out.strip():
        log("Working tree on main is dirty, skipping merge.")
        return False

    msg = get_creative_commit_message(branch)
    code, out, err = run_cmd(f'git merge {branch} --no-ff -m "{msg}"')
    if code != 0:
        log(f"Merge conflict detected on {branch}! Aborting merge.")
        run_cmd("git merge --abort")
        return False

    # Verify merged main
    ok, msg = verify_branch(".")
    if not ok:
        log(f"Post-merge verification failed on main! Rolling back.")
        run_cmd("git reset --hard HEAD~1")
        return False

    log(f"SUCCESS: {branch} successfully merged into main!")

    # Push immediately to GitHub remote
    log(f"Pushing merged main to origin...")
    p_code, p_out, p_err = run_cmd("git push origin main")
    if p_code == 0:
        log("Successfully pushed main to origin!")
    else:
        log(f"Warning: git push returned non-zero: {p_err or p_out}")

    return True

def main():
    log("Starting FunnyGameEngine Autonomous Auto-Merge Daemon...")
    log(f"Monitoring branches: {[b[0] for b in BRANCHES]}")

    while True:
        try:
            for branch, path, folders in BRANCHES:
                if check_branch_diff(branch):
                    log(f"Detected new commits on {branch}. Running verification in {path}...")
                    passed, reason = verify_branch(path)
                    if passed:
                        log(f"Verification PASSED for {branch}!")
                        merge_branch(branch, path)
                    else:
                        log(f"Verification FAILED for {branch}: {reason}")
        except Exception as e:
            log(f"Exception encountered in daemon loop: {e}")

        time.sleep(POLL_INTERVAL)

if __name__ == "__main__":
    main()
