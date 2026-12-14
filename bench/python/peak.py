"""The peak memory of a process, this one or a child that has ended, in MiB."""

import ctypes
import sys


class _Counters(ctypes.Structure):
    _fields_ = [("cb", ctypes.c_ulong), ("faults", ctypes.c_ulong)] + [
        (name, ctypes.c_size_t)
        for name in (
            "peak",
            "now",
            "peak_paged",
            "paged",
            "peak_nonpaged",
            "nonpaged",
            "pagefile",
            "peak_pagefile",
        )
    ]


def peak_mb(handle: int | None = None) -> float:
    """Of the process behind a Windows handle (a `Popen._handle`, also once it has ended), or of this one."""
    if sys.platform != "win32":
        import resource

        # Elsewhere a child's peak is the largest of all children so far: run one command a process, as native.py is
        who = resource.RUSAGE_SELF if handle is None else resource.RUSAGE_CHILDREN
        return resource.getrusage(who).ru_maxrss / (2**20 if sys.platform == "darwin" else 2**10)
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.GetCurrentProcess.restype = ctypes.c_void_p
    kernel.K32GetProcessMemoryInfo.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong]
    counters = _Counters(cb=ctypes.sizeof(_Counters))
    process = kernel.GetCurrentProcess() if handle is None else int(handle)
    if not kernel.K32GetProcessMemoryInfo(process, ctypes.byref(counters), counters.cb):
        raise ctypes.WinError(ctypes.get_last_error())
    return counters.peak / 2**20
