"""Times a native program as a whole process: `native.py SPEC`, a JSON file with `commands` (one a seed), `empty` (the
same program on a graph of two nodes, whose time is its start-up) and the times to stop at. Prints the times without
the start-up and the peak memory as JSON."""

import json
import subprocess
import sys
import time

from core import one_core
from peak import peak_mb


def run(command: list[str]) -> tuple[float, float]:
    clock = time.perf_counter()
    process = subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    try:
        _, errors = process.communicate(timeout=spec["timeoutMs"] / 1000)
    except subprocess.TimeoutExpired:
        process.kill()
        print(json.dumps({"late": True}))
        sys.exit()
    ms = (time.perf_counter() - clock) * 1000
    if process.returncode:
        sys.exit(f"{command[0]} failed: {errors.decode(errors='replace')[-500:]}")
    return ms, peak_mb(getattr(process, "_handle", 0))


with open(sys.argv[1], encoding="utf-8") as file:
    spec = json.load(file)
one_core()
run(spec["empty"])  # from a cold disk
start = min(run(spec["empty"])[0] for _ in range(5))
warm, peak, spent = [], 0.0, 0.0
for command in spec["commands"]:
    ms, mb = run(command)
    warm.append(max(ms - start, 0.0))
    peak = max(peak, mb)
    spent += ms
    if spent > spec["enoughMs"]:
        break
print(json.dumps({"startMs": start, "warmMs": warm, "runs": len(warm), "peakMb": peak}))
