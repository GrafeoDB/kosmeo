"""Holds a run to one processor core, so a library that would share its work out over threads has one, as in a page."""

import os
import sys


def one_core() -> None:
    """For this process and every program it starts from here on. macOS has no way to ask for it."""
    if sys.platform == "win32":
        import ctypes

        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.GetCurrentProcess.restype = ctypes.c_void_p
        kernel.GetProcessAffinityMask.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p]
        kernel.SetProcessAffinityMask.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
        process = kernel.GetCurrentProcess()
        ours, all_cores = ctypes.c_size_t(), ctypes.c_size_t()
        if not kernel.GetProcessAffinityMask(process, ctypes.byref(ours), ctypes.byref(all_cores)):
            raise ctypes.WinError(ctypes.get_last_error())
        # The last one: the first often serves the system's interrupts
        last = 1 << (ours.value.bit_length() - 1)
        if not kernel.SetProcessAffinityMask(process, last):
            raise ctypes.WinError(ctypes.get_last_error())
    elif hasattr(os, "sched_setaffinity"):
        os.sched_setaffinity(0, {max(os.sched_getaffinity(0))})
