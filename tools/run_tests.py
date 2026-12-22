"""Runs every automatic check and writes docs/VALIDATION-REPORT.md. TEST PRISM TRANSFER.bat starts it.

Checks that need a program this computer does not have are reported as skipped, never as passed.
"""
import concurrent.futures, datetime, os, pathlib, re, shutil, subprocess, sys, time

import outside_checks

ROOT = pathlib.Path(__file__).resolve().parent.parent
REPORT = ROOT / "docs" / "VALIDATION-REPORT.md"
UI = ROOT / "app" / "ui"
EXE = ROOT / "target" / "release"
DOT = ".exe" if os.name == "nt" else ""


def steady_cores():
    """Long builds run on CPUs 16 to 31 where there are 32: see docs/DECISIONS.md, entry 2."""
    if os.name == "nt" and (os.cpu_count() or 0) >= 32:
        import ctypes
        k = ctypes.windll.kernel32
        k.GetCurrentProcess.restype = ctypes.c_void_p
        k.SetProcessAffinityMask.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
        k.SetProcessAffinityMask(k.GetCurrentProcess(), 0xFFFF0000)


def run(cmd, cwd=ROOT):
    start = time.time()
    p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
    return p.returncode, p.stdout, time.time() - start


def main():
    steady_cores()
    npm = shutil.which("npm") or "npm"
    rows, failures = [], []

    def add(name, result, detail, output=""):
        rows.append((name, result, detail))
        print(f"{result:8} {name}: {detail}", flush=True)
        if result == "failed":
            failures.append((name, output[-6000:]))

    def engine():
        code, out, secs = run(["cargo", "test", "--workspace", "--locked", "--no-fail-fast"])
        passed = sum(int(n) for n in re.findall(r"test result: \w+\. (\d+) passed", out))
        failed = sum(int(n) for n in re.findall(r"(\d+) failed;", out))
        return "Engine tests", code, f"{passed} passed, {failed} failed, in {secs:.0f} seconds", out

    def licences():
        code, out, _ = run([sys.executable, "tools/third_party.py", "--check"])
        return "Licences", code, "see below" if code else "every dependency has an accepted licence", out

    def window():
        if not (UI / "node_modules").exists():
            run([npm, "ci", "--no-audit", "--no-fund"], UI)
        code, out, _ = run([npm, "run", "build"], UI)
        return "Window interface", code, "type check and build", out

    def contrast():
        code, out, _ = run([shutil.which("node") or "node", "app/ui/contrast.mjs"])
        return "Contrast of text and controls", code, (out.strip().splitlines() or ["no answer"])[-1], out

    def fuzz():
        code, out, _ = run([EXE / "examples" / f"fuzz{DOT}", f"30:{int(time.time())}"])
        lines = [l for l in out.splitlines() if "damaged files read" in l or l.startswith(("No panic", "FAILED", "HANG"))]
        return "Damaged files", code, "; ".join(lines) or "stopped early", out

    # These do not depend on each other, so they run side by side.
    with concurrent.futures.ThreadPoolExecutor() as pool:
        for job in [pool.submit(f) for f in (engine, licences, window, contrast)]:
            name, code, detail, out = job.result()
            add(name, "failed" if code else "passed", detail, out)
        code, out, _ = run(["cargo", "build", "--release", "--locked", "-p", "transfer-cli", "-p", "transfer-engine", "--bin", "prism-transfer-cli", "--example", "fuzz"])
        if code:
            add("Release build of the command line program", "failed", "see below", out)
        else:
            # The outside programs first: the fuzzer keeps every core busy.
            for name, result, detail, out in outside_checks.all_checks(EXE / f"prism-transfer-cli{DOT}", pool):
                add(name, result, detail, out)
            name, code, detail, out = fuzz()
            add(name, "failed" if code else "passed", detail, out)

    commit = run(["git", "rev-parse", "--short", "HEAD"])[1].strip()
    changed = bool(run(["git", "status", "--porcelain"])[1].strip())
    text = [
        "# Validation report",
        "",
        f"Written by `TEST PRISM TRANSFER.bat` on {datetime.date.today().isoformat()}, from commit {commit}"
        + (" with changes not yet committed." if changed else "."),
        "",
        "Every file used is invented. A check whose program is not on this computer is reported as skipped.",
        "",
        "| Check | Result | Detail |",
        "| --- | --- | --- |",
    ]
    text += [f"| {n} | {r} | {d} |" for n, r, d in rows]
    for name, out in failures:
        text += ["", f"## {name}", "", "```", out.strip(), "```"]
    REPORT.write_text("\n".join(text) + "\n", encoding="utf-8", newline="\n")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
