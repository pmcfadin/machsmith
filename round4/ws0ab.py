#!/usr/bin/env python3
"""ws0ab: interleaved A/B wall-clock sessions of CQLite's ws0 end-to-end scan (round 4, test 1).

    ws0ab.py --kind null    --base BIN --cand BIN [--sessions 20]
    ws0ab.py --kind compare --base BIN --cand BIN --null L4-NNNNNN [--sessions 20] [--cand-mem 48G]
    ws0ab.py --selftest

The arms are pinned binaries from round4/build.sh (`<bin>.meta.json` beside each). A session runs
both arms once, in a seeded random order, each as one process inside round4/contained.sh, pinned to
one core: `ws0-scan-bench --passes 2` over work/ws0-corpus; pass 0 is a warm-up and the arm's
statistic is pass 1 (the median of passes 1..P-1 in general). The session's ratio is cand / base.

Noise gate per session, the referee's rules (round4/referee/src/host.rs): host load1 <= 8.0 at every
sample, the core's SMT sibling <= 20% busy, foreign CPU on the pinned core <= 2% of each arm's wall
time, and no cargo or rustc process running. A rejected session is replaced, at most 3 times in a row;
the 4th rejection ends the run as NOISE_GATE_FAILED.

Verdict (compare): the geometric mean of session ratios with a 95% bootstrap interval over sessions,
against T = max(0.05, 2b), b the band of the named null (its own interval's largest distance from
1). WON / LOST / TIED / INCONCLUSIVE as the referee's table. Every run, whatever its outcome after
the lock is taken, appends one record to round4/results/ledger.jsonl with an L4- id.
The lock is round 3's measurement lock, so no other measurement can overlap.
"""
import argparse
import fcntl
import hashlib
import json
import math
import os
import random
import statistics
import subprocess
import sys
import threading
import time

ROOT = "/home/dev/projects/machsmith"
LEDGER = f"{ROOT}/round4/results/ledger.jsonl"
LOCK = f"{ROOT}/work/r3.lock"
CORPUS = f"{ROOT}/work/ws0-corpus"
CONTAINED = f"{ROOT}/round4/contained.sh"
PERF = os.environ.get("R3_PERF", "/usr/lib/linux-tools/7.0.0-42-generic/perf")
PASSES = 2  # pass 0 warms, pass 1 is timed (D4-6: a bump arena must cover the whole process)
SIBLING_OFFSET = 16
MAX_LOAD = 8.0  # owner, D4-19 (was 4.0)
MAX_SIBLING = 0.20
MAX_FOREIGN = 0.02
MAX_REPLACEMENTS = 3
SEED = 0x6D7378
T_FLOOR = 0.05


# ---------------------------------------------------------------- statistics (as the referee)
def bootstrap(ratios, n_res=10000, seed=SEED):
    logs = [math.log(r) for r in ratios]
    n = len(logs)
    rng = random.Random(seed)
    means = sorted(math.exp(sum(logs[rng.randrange(n)] for _ in range(n)) / n) for _ in range(n_res))

    def pct(p):
        pos = p * (len(means) - 1)
        i, f = int(pos), pos - int(pos)
        return means[i] * (1 - f) + means[i + 1] * f if i + 1 < len(means) else means[i]

    return dict(point=math.exp(sum(logs) / n), lo=pct(0.025), hi=pct(0.975))


def band(iv):
    return max(1 - iv["lo"], iv["hi"] - 1)


def verdict(iv, t):
    if iv["hi"] < 1 - t:
        return "WON"
    if iv["lo"] > 1 + t:
        return "LOST"
    if iv["lo"] >= 1 - t and iv["hi"] <= 1 + t:
        return "TIED"
    return "INCONCLUSIVE"


# ---------------------------------------------------------------- host
def cpu_busy(core):
    with open("/proc/stat") as f:
        for line in f:
            if line.startswith(f"cpu{core} "):
                v = [int(x) for x in line.split()[1:]]
                return sum(v) - v[3] - v[4]  # minus idle and iowait
    return None


def load1():
    return float(open("/proc/loadavg").read().split()[0])


def cargo_running():
    out = []
    for pid in os.listdir("/proc"):
        if pid.isdigit():
            try:
                c = open(f"/proc/{pid}/comm").read().strip()
            except OSError:
                continue
            if c in ("cargo", "rustc"):
                out.append(int(pid))
    return out


def choose_core():
    exe = f"{ROOT}/work/target/r4-tool/debug/r4"
    return int(subprocess.run([exe, "choose-core"], capture_output=True, text=True, check=True).stdout.split()[-1])


class Monitor:
    """Samples load1, cargo/rustc presence and the sibling core every second during a session."""

    def __init__(self, core):
        self.core, self.sib = core, core + SIBLING_OFFSET
        self.samples, self.stop = [], threading.Event()
        self.tck = os.sysconf("SC_CLK_TCK")
        self.sib0, self.t0 = cpu_busy(self.sib), time.monotonic()
        self.th = threading.Thread(target=self.run, daemon=True)
        self.th.start()

    def run(self):
        while not self.stop.is_set():
            self.samples.append((load1(), cargo_running()))
            self.stop.wait(1.0)

    def finish(self):
        self.stop.set()
        self.th.join()
        self.samples.append((load1(), cargo_running()))
        wall = time.monotonic() - self.t0
        sib = (cpu_busy(self.sib) - self.sib0) / self.tck / wall if wall > 0 else None
        return dict(max_load1=max(s[0] for s in self.samples), cargo_pids=sorted({p for s in self.samples for p in s[1]}),
                    sibling_util=sib)


# ---------------------------------------------------------------- one arm
def run_arm(bin_path, core, mem, scratch):
    perf_out = f"{scratch}/perf.{os.getpid()}.csv"
    cmd = [CONTAINED, "--mem", mem, "--", "taskset", "-c", str(core), PERF, "stat", "-x,", "-o", perf_out,
           "-e", "instructions:u,cycles:u", bin_path, "--corpus", CORPUS, "--passes", str(PASSES)]
    tck = os.sysconf("SC_CLK_TCK")
    b0, t0 = cpu_busy(core), time.monotonic()
    ru0 = os.times()
    p = subprocess.run(cmd, capture_output=True, text=True)
    wall = time.monotonic() - t0
    b1 = cpu_busy(core)
    ru1 = os.times()
    own = (ru1.children_user - ru0.children_user) + (ru1.children_system - ru0.children_system)
    res = dict(exit=p.returncode, wall_s=wall, stderr_tail=p.stderr[-600:])
    # the scope runs the process outside our process tree's accounting, so own CPU is taken from
    # the bench's own pass times when children accounting is empty
    try:
        j = json.loads(p.stdout)
        passes = [x["secs"] for x in j["passes"]]
        res["passes"] = passes
        res["rows"] = [x["rows"] for x in j["passes"]]
        res["setup_secs"] = j.get("setup_secs")
        res["stat"] = statistics.median(passes[1:])
    except (ValueError, KeyError):
        res["stat"] = None
    own_s = own if own > 0 else (sum(res.get("passes", [])) + (res.get("setup_secs") or 0))
    busy = (b1 - b0) / tck if b0 is not None and b1 is not None else None
    res["foreign_frac"] = max(0.0, busy - own_s) / wall if busy is not None and wall > 0 else None
    try:
        for line in open(perf_out):
            f = line.strip().split(",")
            if len(f) > 2 and f[0].strip().isdigit():
                res[f[2].split(":")[0]] = int(f[0])
        os.unlink(perf_out)
    except OSError:
        pass
    for line in p.stderr.splitlines():
        if line.startswith("r4-bump:"):
            res["bump"] = line
    return res


def meta(bin_path):
    m = json.load(open(bin_path + ".meta.json"))
    h = hashlib.sha256(open(bin_path, "rb").read()).hexdigest()
    if h != m["sha256"]:
        sys.exit(f"ws0ab: {bin_path} sha256 {h} differs from its manifest {m['sha256']}")
    return dict(bin=bin_path, sha256=h, rev=m)


# ---------------------------------------------------------------- ledger
def ledger_append(kind, body):
    with open(LEDGER + ".lock", "a") as lk:
        fcntl.flock(lk, fcntl.LOCK_EX)
        n = 0
        if os.path.exists(LEDGER):
            for line in open(LEDGER):
                if line.strip():
                    n = max(n, int(json.loads(line)["id"][3:]))
        rid = f"L4-{n + 1:06d}"
        rec = dict(id=rid, kind=kind, at=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), **body)
        with open(LEDGER, "a") as f:
            f.write(json.dumps(rec, sort_keys=True) + "\n")
    return rid


def ledger_get(rid):
    for line in open(LEDGER):
        r = json.loads(line)
        if r["id"] == rid:
            return r
    sys.exit(f"ws0ab: {rid} is not in {LEDGER}")


def git_state():
    c = subprocess.run(["git", "-C", ROOT, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    d = subprocess.run(["git", "-C", ROOT, "status", "--porcelain"], capture_output=True, text=True).stdout.split("\n")
    return dict(commit=c, dirty_paths=sorted({l[3:] for l in d if l.strip()}))


# ---------------------------------------------------------------- main
def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--kind", choices=["null", "compare"])
    ap.add_argument("--base")
    ap.add_argument("--cand")
    ap.add_argument("--null")
    ap.add_argument("--sessions", type=int, default=20)
    ap.add_argument("--base-mem", default="16G")
    ap.add_argument("--cand-mem", default="16G")
    ap.add_argument("--core", type=int)
    ap.add_argument("--note", default="")
    ap.add_argument("--selftest", action="store_true")
    a = ap.parse_args()
    if a.selftest:
        return selftest()
    if not (a.kind and a.base and a.cand) or (a.kind == "compare" and not a.null):
        ap.error("--kind, --base, --cand and (for compare) --null are required")
    base, cand = meta(a.base), meta(a.cand)
    t = None
    if a.kind == "compare":
        nr = ledger_get(a.null)
        if nr.get("status") != "OK" or nr.get("kind") != "ws0-null":
            sys.exit(f"ws0ab: {a.null} is not an OK ws0-null")
        if nr["base"]["sha256"] != base["sha256"]:
            sys.exit(f"ws0ab: {a.null} was measured on another base binary")
        t = max(T_FLOOR, 2 * nr["b"])
    scratch = f"{ROOT}/work/r4/scratch"
    os.makedirs(scratch, exist_ok=True)
    lk = open(LOCK, "a")
    try:
        fcntl.flock(lk, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        sys.exit(f"ws0ab: {LOCK} is held by another measurement")
    core = a.core if a.core is not None else choose_core()
    body = dict(workload="ws0", base=base, cand=cand, core=core, passes=PASSES, corpus=CORPUS,
                sessions_requested=a.sessions, null_ref=a.null, T=t, note=a.note,
                host_start=dict(load1=load1(), cargo_pids=cargo_running()), machsmith=git_state(),
                rule=dict(max_load1=MAX_LOAD, max_sibling=MAX_SIBLING, max_foreign=MAX_FOREIGN,
                          max_replacements=MAX_REPLACEMENTS), sessions=[])
    # warm the page cache once: every timed pass is a warm pass
    data = [os.path.join(dp, f) for dp, _, fs in os.walk(CORPUS) for f in fs if f.endswith("Data.db")]
    for d in data:
        subprocess.run(["cat", d], stdout=subprocess.DEVNULL)
    status, reason, valid, in_a_row = "OK", None, [], 0
    rng = random.Random(SEED ^ int(time.time()))
    idx = 0
    try:
        while len(valid) < a.sessions:
            order = ["base", "cand"] if rng.random() < 0.5 else ["cand", "base"]
            mon = Monitor(core)
            arms = {}
            for arm in order:
                arms[arm] = run_arm(base["bin"] if arm == "base" else cand["bin"], core,
                                    a.base_mem if arm == "base" else a.cand_mem, scratch)
            host = mon.finish()
            rej = None
            for arm, r in arms.items():
                if r["exit"] != 0 or r["stat"] is None:
                    rej = f"{arm} failed (exit {r['exit']}): {r['stderr_tail'][-200:]}"
                elif r["foreign_frac"] is not None and r["foreign_frac"] > MAX_FOREIGN:
                    rej = f"{arm} foreign CPU {r['foreign_frac']:.3f} > {MAX_FOREIGN}"
            if rej is None and host["max_load1"] > MAX_LOAD:
                rej = f"load1 {host['max_load1']} > {MAX_LOAD}"
            if rej is None and host["sibling_util"] is not None and host["sibling_util"] > MAX_SIBLING:
                rej = f"sibling {host['sibling_util']:.3f} > {MAX_SIBLING}"
            if rej is None and host["cargo_pids"]:
                rej = f"cargo/rustc running: {host['cargo_pids'][:5]}"
            s = dict(index=len(valid), attempt=idx, order=order, arms=arms, host=host, rejection=rej)
            if rej is None:
                s["ratio"] = arms["cand"]["stat"] / arms["base"]["stat"]
                valid.append(s["ratio"])
                in_a_row = 0
            else:
                in_a_row += 1
            body["sessions"].append(s)
            idx += 1
            print(f"session {len(valid)}/{a.sessions} attempt {idx}: "
                  + (f"ratio {s['ratio']:.4f}" if rej is None else f"REJECTED {rej}"), file=sys.stderr, flush=True)
            if in_a_row > MAX_REPLACEMENTS:
                status, reason = "NOISE_GATE_FAILED", f"{in_a_row} sessions rejected in a row (max {MAX_REPLACEMENTS} replaced)"
                break
    except KeyboardInterrupt:
        status, reason = "ABORTED", "interrupted"
    body.update(status=status, reason=reason, sessions_completed=len(valid),
                sessions_rejected=sum(1 for s in body["sessions"] if s["rejection"]))
    if status == "OK":
        iv = bootstrap(valid)
        body["interval"] = iv
        if a.kind == "null":
            body["b"] = band(iv)
            body["T_implied"] = max(T_FLOOR, 2 * body["b"])
        else:
            body["verdict"] = verdict(iv, t)
            body["REGRESSION"] = iv["lo"] > 1 + t
        for arm in ("base", "cand"):
            ins = [s["arms"][arm].get("instructions") for s in body["sessions"] if not s["rejection"]]
            if all(ins):
                body[f"{arm}_instructions_median"] = statistics.median(ins)
    rid = ledger_append("ws0-null" if a.kind == "null" else "ws0-compare", body)
    out = dict(id=rid, status=status, reason=reason, interval=body.get("interval"), b=body.get("b"),
               T=t, verdict=body.get("verdict"))
    print(json.dumps(out))
    return 0 if status == "OK" else 1


def selftest():
    assert verdict(dict(point=0.6, lo=0.58, hi=0.62), 0.05) == "WON"
    assert verdict(dict(point=1.2, lo=1.1, hi=1.3), 0.05) == "LOST"
    assert verdict(dict(point=1.0, lo=0.98, hi=1.02), 0.05) == "TIED"
    assert verdict(dict(point=0.97, lo=0.93, hi=1.01), 0.05) == "INCONCLUSIVE"
    iv = bootstrap([1.0] * 20)
    assert abs(iv["lo"] - 1) < 1e-12 and abs(iv["hi"] - 1) < 1e-12
    iv = bootstrap([0.9, 1.1] * 10)
    assert iv["lo"] < iv["point"] < iv["hi"] and abs(band(iv) - max(1 - iv["lo"], iv["hi"] - 1)) < 1e-12
    print("ws0ab selftest OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
