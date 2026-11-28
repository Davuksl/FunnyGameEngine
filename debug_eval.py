import subprocess
import os
from pathlib import Path

ROOT_DIR = Path(r'C:\Users\javae\OneDrive\Документы\github\repos\FunnyGameEngine').resolve()
target_path = '.'
full_path = (ROOT_DIR / target_path).resolve()
print(f'ROOT_DIR: {ROOT_DIR}')
print(f'full_path: {full_path}')
print(f'Exists: {full_path.exists()}')

result = subprocess.run('cargo check --quiet', cwd=full_path, shell=True, capture_output=True, text=True, timeout=35)
print(f'Return code: {result.returncode}')
print(f'stdout: {result.stdout[:500]}')
print(f'stderr: {result.stderr[:500]}')