"""Compatibility entry point for the vector asset generator."""
import subprocess
import sys
from pathlib import Path

subprocess.run(["node", str(Path(__file__).with_suffix(".mjs")), *sys.argv[1:]], check=True)
