"""Check local Connect discovery and measure idle resources on the build runner."""
import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import time
from urllib.error import URLError
from urllib.request import ProxyHandler, build_opener

import psutil


def counters(root):
    processes = [root, *root.children(recursive=True)]
    rss = 0
    cpu = 0.0
    for process in processes:
        usage = process.cpu_times()
        cpu += usage.user + usage.system
        rss += process.memory_info().rss
    return rss, cpu


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("launcher", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--gui", action="store_true")
    args = parser.parse_args()
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]

    name = "Rustify" if args.gui else "Rustify CI Receiver"
    command = [str(args.launcher.resolve())]
    if args.launcher.suffix == ".AppImage":
        command.append("--appimage-extract-and-run")
    if args.gui:
        command.extend(["--start-receiver", "--receiver-port", str(port)])
    else:
        command.extend(["--name", name, "--port", str(port)])
    opener = build_opener(ProxyHandler({}))
    url = f"http://127.0.0.1:{port}/?action=getInfo"
    env = {**os.environ, "LIBRESPOT_DISABLE_DISCOVERY": "1"}
    start = time.monotonic()
    launcher = subprocess.Popen(
        command,
        env=env,
    )
    root = psutil.Process(launcher.pid)
    try:
        for _ in range(100):
            if launcher.poll() is not None:
                raise RuntimeError(f"Rustify exited before discovery was ready: {launcher.returncode}")
            try:
                with opener.open(url, timeout=0.25) as response:
                    info = json.load(response)
                if info.get("remoteName") != name or info.get("statusString") != "OK":
                    raise RuntimeError("Unexpected Connect discovery response")
                break
            except (URLError, TimeoutError):
                time.sleep(0.1)
        else:
            raise RuntimeError("Rustify Connect discovery never became ready")

        ready = time.monotonic()
        _, cpu_before = counters(root)
        samples = []
        for _ in range(10):
            time.sleep(0.5)
            rss, cpu_after = counters(root)
            samples.append(rss)
        elapsed = time.monotonic() - ready
        result = {
            "discovery_ready_ms": round((ready - start) * 1000),
            "idle_peak_rss_bytes": max(samples),
            "idle_cpu_percent_of_one_core": round(100 * (cpu_after - cpu_before) / elapsed, 2),
            "idle_sample_seconds": round(elapsed, 2),
        }
        args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(result))
    finally:
        children = root.children(recursive=True) if root.is_running() else []
        for process in [*reversed(children), root]:
            try:
                process.terminate()
            except psutil.NoSuchProcess:
                pass
        _, alive = psutil.wait_procs([*children, root], timeout=3)
        for process in alive:
            try:
                process.kill()
            except psutil.NoSuchProcess:
                pass
        launcher.wait(timeout=3)


if __name__ == "__main__":
    main()
