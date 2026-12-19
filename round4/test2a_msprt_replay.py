#!/usr/bin/env python3
"""Test 2A: replay round 2 and round 3 referee sessions through an anytime-valid sequential rule.

For every OK referee record with per-session data, take the per-session statistic the referee uses
(geometric mean of cand/base ratios over the target cases, else over all cases), work on the log
scale, and run a two-sided normal-mixture confidence sequence (Robbins; Howard et al. 2021) after
each session. Stop as soon as the sequence lies wholly inside one of the referee's verdict regions:

    WON   hi < log(1 - T)        LOST  lo > log(1 + T)
    TIED  log(1 - T) <= lo and hi <= log(1 + T)

otherwise run to the record's own session count and take the fixed-n bootstrap verdict there.
The question is how many sessions the stop saves and whether any verdict differs from the record.

The variance is a running plug-in estimate (exact validity needs a known variance; this is the usual
practical form), with a burn-in of MIN_N sessions and a floor. The variant "sd from all sessions" is
an oracle, shown only to bound the effect of the plug-in.
Reads the frozen ledgers; writes nothing but stdout.
"""
import json
import math
import random
import sys

ALPHA = 0.05
MIN_N = 5
T_OPT = 8  # sessions at which the boundary is tightest
SD_FLOOR = 0.002
LEDGERS = ["round2/results/ledger.jsonl", "round3/results/ledger.jsonl"]


def rho2(alpha=ALPHA, t_opt=T_OPT):
    a = -2 * math.log(alpha)
    return (a + math.log(a + 1)) / t_opt


def cs_halfwidth(t, sd, alpha=ALPHA):
    r2 = rho2(alpha)
    return sd * math.sqrt(2 * (t * r2 + 1) / (t * t * r2) * math.log(math.sqrt(t * r2 + 1) / alpha))


def bootstrap(logs, n_res=10000, seed=0x6D7378):
    rng = random.Random(seed)
    n = len(logs)
    means = sorted(sum(logs[rng.randrange(n)] for _ in range(n)) / n for _ in range(n_res))

    def pct(p):
        pos = p * (len(means) - 1)
        i, f = int(pos), pos - int(pos)
        return means[i] * (1 - f) + means[i + 1] * f if i + 1 < len(means) else means[i]

    return sum(logs) / n, pct(0.025), pct(0.975)


def region(lo, hi, t):
    a, b = math.log(1 - t), math.log(1 + t)
    if hi < a:
        return "WON"
    if lo > b:
        return "LOST"
    if lo >= a and hi <= b:
        return "TIED"
    return None


def fixed_verdict(lo, hi, t):
    return region(lo, hi, t) or "INCONCLUSIVE"


def session_ratio(case):
    return case["ratio"] if isinstance(case, dict) else float(case)


def per_session_logs(rec):
    cases = None
    for key in ("target_cases", "targets", "cases"):
        v = rec.get(key)
        if isinstance(v, dict):
            v = list(v)
        if isinstance(v, list) and v and all(isinstance(c, str) for c in v):
            cases = v
            break
    if cases is None:
        return []
    out = []
    for s in rec["sessions"]:
        if s.get("rejection"):
            continue
        sc = s["cases"]
        rs = [session_ratio(sc[c]) for c in cases if c in sc]
        if len(rs) != len(cases):
            continue
        out.append(sum(math.log(r) for r in rs) / len(rs))
    return out


def replay(logs, t, oracle_sd=None):
    for n in range(MIN_N, len(logs) + 1):
        xs = logs[:n]
        m = sum(xs) / n
        sd = oracle_sd if oracle_sd is not None else math.sqrt(sum((x - m) ** 2 for x in xs) / (n - 1))
        h = cs_halfwidth(n, max(sd, SD_FLOOR))
        v = region(m - h, m + h, t)
        if v:
            return n, v, math.exp(m)
    return len(logs), None, None


def main():
    rows = []
    for path in LEDGERS:
        for line in open(path):
            r = json.loads(line)
            if not isinstance(r.get("sessions"), list) or r.get("status") != "OK":
                continue
            if r.get("test_mode"):
                continue
            kind = r["kind"]
            t = r.get("T") or (0.05 if kind == "null" else None)
            if not t:
                continue
            logs = per_session_logs(r)
            if len(logs) < MIN_N:
                continue
            m, lo, hi = bootstrap(logs)
            fixed = fixed_verdict(lo, hi, t)
            recorded = r.get("verdict") or (r.get("verdicts") or {}).get("workload", {}).get("verdict") if isinstance(r.get("verdicts"), dict) else r.get("verdict")
            m_all = sum(logs) / len(logs)
            sd_all = math.sqrt(sum((x - m_all) ** 2 for x in logs) / (len(logs) - 1))
            n_stop, seq, pt = replay(logs, t)
            n_or, seq_or, _ = replay(logs, t, oracle_sd=sd_all)
            rows.append(dict(id=r["id"], kind=kind, wl=r.get("workload"), N=len(logs), T=t, point=math.exp(m),
                             fixed=fixed, recorded=recorded, n_stop=n_stop, seq=seq or "(ran to N)",
                             final=seq or fixed, n_or=n_or, seq_or=seq_or or "(ran to N)", sd=sd_all))
    hdr = "| record | kind | workload | N | T | point | fixed-N verdict | stop at | sequential verdict | agrees | oracle-sd stop |"
    print(hdr)
    print("|" + "---|" * 11)
    flips = 0
    saved = total = 0
    for x in rows:
        agree = x["final"] == x["fixed"]
        flips += not agree
        saved += x["N"] - x["n_stop"]
        total += x["N"]
        print(f"| {x['id']} | {x['kind']} | {x['wl']} | {x['N']} | {x['T']:.4f} | {x['point']:.4f} | {x['fixed']} "
              f"| {x['n_stop']} | {x['seq']} | {'yes' if agree else '**NO**'} | {x['n_or']} {x['seq_or']} |")
    print()
    print(f"records: {len(rows)}; sessions run: {total}; sessions the stop would have saved: {saved} "
          f"({100 * saved / total:.0f}%); verdicts that differ from fixed-N: {flips}")
    for k in ("WON", "LOST", "TIED", "INCONCLUSIVE"):
        sel = [x for x in rows if x["fixed"] == k]
        if sel:
            print(f"- fixed-N {k}: {len(sel)} records, mean stop {sum(x['n_stop'] for x in sel) / len(sel):.1f} "
                  f"of mean N {sum(x['N'] for x in sel) / len(sel):.1f}")
    return 1 if flips else 0


if __name__ == "__main__" and "--simulate" not in sys.argv:
    sys.exit(main())


def simulate(n_sims=4000, n_max=20, seed=7):
    """False-call rates of the sequential rule, by resampling real null sessions.

    Pools the per-session logs of every OK null record (each centred on its own mean, so the true
    ratio is exactly 1), then draws synthetic runs of n_max sessions with a true shift of
    log(ratio). Reports how often the rule stops on a verdict that is wrong for that shift:
    at ratio 1.0 any WON/LOST is a false positive; at 1 - T/2 or 1 + T/2 the truth is inside the
    TIED region, so WON/LOST is wrong; at 1 - 2T a TIED is wrong.
    """
    pools = []
    for path in LEDGERS:
        for line in open(path):
            r = json.loads(line)
            if r.get("kind") == "null" and r.get("status") == "OK" and isinstance(r.get("sessions"), list):
                xs = per_session_logs(r)
                if len(xs) >= 10:
                    m = sum(xs) / len(xs)
                    pools.append((r["id"], [x - m for x in xs]))
    rng = random.Random(seed)
    t = 0.05
    print()
    print(f"simulation: {n_sims} synthetic runs per row, up to {n_max} sessions, T = {t}, "
          f"null pools {', '.join(p[0] for p in pools)}")
    print("| true ratio | WON | LOST | TIED | ran to N | wrong calls | mean stop |")
    print("|---|---|---|---|---|---|---|")
    for ratio, wrong in ((1.0, {"WON", "LOST"}), (1 - t / 2, {"WON", "LOST"}), (1 + t / 2, {"WON", "LOST"}),
                         (1 - 2 * t, {"TIED", "LOST"}), (0.7, {"TIED", "LOST"})):
        counts = {"WON": 0, "LOST": 0, "TIED": 0, None: 0}
        stops = 0
        for _ in range(n_sims):
            _, pool = pools[rng.randrange(len(pools))]
            logs = [pool[rng.randrange(len(pool))] + math.log(ratio) for _ in range(n_max)]
            n, v, _ = replay(logs, t)
            counts[v] += 1
            stops += n
        bad = sum(counts[k] for k in wrong)
        print(f"| {ratio:.3f} | {counts['WON']} | {counts['LOST']} | {counts['TIED']} | {counts[None]} "
              f"| {bad} ({100 * bad / n_sims:.2f}%) | {stops / n_sims:.1f} |")


if __name__ == "__main__" and "--simulate" in sys.argv:
    simulate()
