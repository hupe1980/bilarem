"""Independent recomputation of the BilAReM formulas in Python's decimal module.

Written from the text (BK6-23-241, chapter 2.1.3 and 3; BK8-26-001-A, Tenorziffer 2),
not from the Rust code. It draws
deterministic pseudo-random inputs, computes each formula, and writes `cases.csv`; the
Rust test `tests/oracle.rs` recomputes every row with bilarem and compares.

    python3 -I tests/oracle/oracle.py           # regenerate cases.csv
    python3 -I tests/oracle/oracle.py --check   # fail if cases.csv is stale
"""

import sys
from datetime import datetime, timedelta, timezone
from decimal import ROUND_HALF_UP, Decimal, getcontext
from pathlib import Path

getcontext().prec = 40
Q = Decimal("0.25")
OUT = Path(__file__).with_name("cases.csv")
N = 400


class Rng:
    """A 64-bit LCG, so the cases never depend on Python's random module."""

    def __init__(self, seed):
        self.s = seed

    def next(self):
        self.s = (self.s * 6364136223846793005 + 1442695040888963407) % 2**64
        return self.s >> 11

    def kw(self, hi=5000):
        return Decimal(self.next() % (hi * 1000)) / 1000

    def maybe(self, hi=5000):
        return self.kw(hi) if self.next() % 3 == 0 else None


def r3(x):
    return x.quantize(Decimal("0.001"), rounding=ROUND_HALF_UP)


def bounded(first, *rest):
    """min over the terms that are present; the first minimal term binds."""
    terms = [t for t in (first, *rest) if t[1] is not None]
    best = terms[0]
    for t in terms[1:]:
        if t[1] < best[1]:
            best = t
    return best


def wind_exact(theo, ist, vz_theo, mba, bean, lim, nenn):
    kf_theo = ist * theo / vz_theo  # 3.2.2.1, KF = P_VZ,ist / P_VZ,theo
    first = ("RatedCap", nenn) if kf_theo > nenn else ("CorrectedTheoretical", kf_theo)
    b = bounded(first, ("Market", mba), ("Available", bean))
    return b[0], max(Decimal(0), (b[1] - lim) * Q)


def wind_flat(p0, inst, mba, bean, lim):  # 3.2.2.3
    b = bounded(("LastUnrestricted", p0), ("Installed", inst), ("Market", mba), ("Available", bean))
    return b[0], max(Decimal(0), (b[1] - lim) * Q)


def solar_exact(g_i, ist, g_vz, wr, mba, bean, lim, nenn):  # 3.2.4.1
    scaled = ist * g_i / g_vz
    first = ("RatedCap", nenn) if scaled > nenn else ("CorrectedTheoretical", scaled)
    b = bounded(first, ("Inverter", wr), ("Market", mba), ("Available", bean))
    return b[0], max(Decimal(0), (b[1] - lim) * Q)


def plant_factor(epoch):  # 3.2.4.3, the table in UTC+1
    t = datetime.fromtimestamp(epoch, timezone(timedelta(hours=1)))
    m = t.hour * 60 + t.minute
    if 3 <= t.month <= 10:
        bands = [(360, 540, "0.2456"), (540, 900, "0.6189"), (900, 1140, "0.2456")]
    else:
        bands = [(540, 600, "0.2796"), (600, 840, "0.5030"), (840, 1005, "0.2796")]
    for lo, hi, af in bands:
        if lo <= m < hi:
            return Decimal(af)
    return Decimal(0)


def solar_flat(epoch, inst, wr, mba, bean, lim):
    b = bounded(("PlantFactor", plant_factor(epoch) * inst), ("Inverter", wr), ("Market", mba), ("Available", bean))
    return b[0], max(Decimal(0), (b[1] - lim) * Q)


def dispatch_exact(plan, lim, positive):  # 3.3.1
    w = (plan - lim) * Q
    return "Planned", (min(Decimal(0), w) if positive else max(Decimal(0), w))


def dispatch_flat(p0, bean, lim, positive):  # 3.3.2
    if positive:
        eff = lim if bean is None else min(lim, bean)
        return "LastUnrestricted", min(Decimal(0), (p0 - eff) * Q)
    b = bounded(("LastUnrestricted", p0), ("Available", bean))
    return b[0], max(Decimal(0), (b[1] - lim) * Q)


UNDERFILLED = "underfilled"


def bin_factor(powers, minutes, zert):  # 3.2.3.2, KF_LBin
    if len(powers) < 3 or len(powers) * minutes < 30:
        return UNDERFILLED, None
    return "valid", max(Decimal(0), sum(powers) / len(powers) / zert)


def bin_chain(speed, month, previous, following, year):  # 3.2.3.2, substitutes
    tenth = speed.quantize(Decimal("0.1"), rounding=ROUND_HALF_UP)  # 3.2.2.1
    if tenth < 3 or tenth > 25:  # cut-in, cut-out
        return "OutsideCurve", Decimal(1)
    b = int((speed * 2).quantize(Decimal(1), rounding=ROUND_HALF_UP))  # 0.5 m/s, centred
    sources = [("Month", month), ("PreviousMonth", previous), ("FollowingMonth", following)]
    for name, factors in [*sources, ("TwelveMonthMean", year)]:
        for index, factor in factors:
            if index == b:
                return name, factor
    return "Default", Decimal(1)


def opt(x):
    return "" if x is None else str(x)


def rows():
    rng = Rng(20260507)
    for _ in range(N):
        a = [rng.kw(), rng.kw(), rng.kw() + Decimal("0.001"), rng.maybe(), rng.maybe(), rng.kw(800), rng.kw()]
        b, v = wind_exact(*a)
        yield ["wind_exact", *map(opt, a), b, r3(v)]
    for _ in range(N):
        a = [rng.kw(), rng.kw(), rng.maybe(), rng.maybe(), rng.kw(800)]
        b, v = wind_flat(*a)
        yield ["wind_flat", *map(opt, a), b, r3(v)]
    for _ in range(N):
        a = [rng.kw(1), rng.kw(), rng.kw(1) + Decimal("0.001"), rng.kw(), rng.maybe(), rng.maybe(), rng.kw(800), rng.kw()]
        b, v = solar_exact(*a)
        yield ["solar_exact", *map(opt, a), b, r3(v)]
    start = 1767225600  # 2026-01-01T00:00Z
    for _ in range(N):
        epoch = start + (rng.next() % (2 * 365 * 96)) * 900
        a = [rng.kw(), rng.kw(), rng.maybe(), rng.maybe(), rng.kw(300)]
        b, v = solar_flat(epoch, *a)
        yield ["solar_flat", str(epoch), *map(opt, a), b, r3(v)]
    for _ in range(N):
        pos = rng.next() % 2 == 0
        a = [rng.kw(), rng.kw()]
        b, v = dispatch_exact(*a, pos)
        yield ["dispatch_exact", *map(opt, a), "positive" if pos else "negative", b, r3(v)]
    for _ in range(N):
        pos = rng.next() % 2 == 0
        a = [rng.kw(), rng.maybe(), rng.kw()]
        b, v = dispatch_flat(*a, pos)
        yield ["dispatch_flat", *map(opt, a), "positive" if pos else "negative", b, r3(v)]
    for _ in range(N):
        lost, bal, price = rng.kw(), rng.kw(), rng.kw(500) - 100
        v = (lost - bal) * price / 1000  # 2.1.3
        yield ["financial_correction", str(lost), str(bal), str(price), "", r3(v)]
    for _ in range(N):
        powers = [rng.kw() - 1000 for _ in range(1 + rng.next() % 8)]
        minutes, zert = [1, 5, 10, 15][rng.next() % 4], rng.kw() + Decimal("0.001")
        state, kf = bin_factor(powers, minutes, zert)
        yield ["bin_factor", "|".join(map(str, powers)), minutes, zert, state, "" if kf is None else f"{kf:.12f}"]
    for _ in range(N):
        speed = Decimal(rng.next() % 3000) / 100
        near = int(speed * 2)
        # Each source holds some of the bins around the speed, in no order.
        lists = [[(b, rng.kw(2)) for b in (near + 1, near, near + 2) if rng.next() % 4 == 0] for _ in range(4)]
        source, kf = bin_chain(speed, *lists)
        yield ["bin_chain", speed, *("|".join(f"{b}:{f}" for b, f in fs) for fs in lists), source, f"{kf:.3f}"]
    for _ in range(N):
        lost, id_aep, rebap = rng.kw() - 1000, rng.kw(1000) - 500, rng.kw(4000) - 1000
        # BK8-26-001-A 2.2, 2.3, 2.6: MWh × (72.5 % ID-AEP + 27.5 % reBAP + 1.35 EUR/MWh), signed
        v = lost / 1000 * (Decimal("0.725") * id_aep + Decimal("0.275") * rebap + Decimal("1.35"))
        yield ["reimbursement", str(lost), str(id_aep), str(rebap), "", r3(v)]


def render():
    return "".join(",".join(map(str, r)) + "\n" for r in rows())


def main():
    text = render()
    if "--check" in sys.argv[1:]:
        if not OUT.exists() or OUT.read_text() != text:
            sys.exit(f"{OUT} is stale: run python3 -I tests/oracle/oracle.py")
        print(f"oracle: {text.count(chr(10))} cases up to date")
        return
    OUT.write_text(text)
    print(f"oracle: wrote {text.count(chr(10))} cases")


if __name__ == "__main__":
    main()
