"""Python 3.10+ fixture checks. No network or external Python packages."""
from __future__ import annotations

import argparse
from collections import Counter
from hashlib import sha256
from itertools import product
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parent
EX = ROOT / 'examples'


def require(ok, what):
    if not ok:
        raise RuntimeError(what)


def canonical(x):
    return json.dumps(x, sort_keys=True, separators=(',', ':'), ensure_ascii=False).encode()


def load(f):
    return json.loads((EX / f).read_bytes())


def check_program(d):
    # This is an independent calculation for the shipped fixture, not a DSL interpreter.
    valid = [(x, t) for x in range(-3, 4) for t in range(-1, 2) if abs(x-t) <= 1]
    errs = [abs(x//2 - t) for x,t in valid]
    idx = next(i for i,e in enumerate(errs) if e)
    a,b = valid[idx]
    bad = sum(e > 0 for e in errs)
    require(d['example'] == dict(zip(('X','T'), valid[0])), 'first admissible input')
    require(d['summary'] == {
        'total':21, 'eligible':len(valid), 'failed':bad,
        'first':{'id':'accurate','out':a//2,'values':{'X':a,'T':b}},
        'goals':[{'id':'accurate','failed':bad},
                 {'id':'withinOne','failed':sum(e > 1 for e in errs)}]
    }, 'integer summary')


def observe(model, row):
    # Recurrence expanded for exactly three nodes. Evaluate in real time.
    xy,xz,yz,lag = model
    fixed = row['fix']
    def y(name,t):
        if t < 0:
            return 0
        if name in fixed:
            return fixed[name]
        if name == 'X':
            return 0
        x = y('X', t-lag)
        if name == 'Y':
            return xy*x
        s = xz*x+yz*y('Y', t-lag)
        return (s > 0) - (s < 0)
    return tuple(None if key in fixed else y(key, row['time'] or 12) for key in 'XYZ')


def check_identify(d):
    req = load('identify.json')
    obs = req['observations']
    hold = req['holdout']
    universe = list(product((-1,0,1),(-1,0,1),(-1,0,1),(1,2)))
    fits = lambda m, rows: all(observe(m, q) == tuple(q['values']) for q in rows)
    live = [m for m in universe if fits(m, obs)]
    live.sort(key=lambda m:(m[2],m[1],m[0],m[3]))
    require(d['examined']==len(universe) and d['compatible']==len(live), 'finite set')
    require(d['graphs']==len({m[:3] for m in live}), 'graph count')
    require(d['jointCover']==sum(fits(m,hold) for m in live), 'joint coverage')
    payload = bytes(i for a,b,c,t in live for i in (a+1,b+1,c+1,t))
    require(d['setHash']==sha256(payload).hexdigest(),'candidate fingerprint')
    for k,fields in [('dataHash',['observations','holdout']),
                     ('policyHash',['schema','nodes','lags','designs','assumptions'])]:
        require(d[k]==sha256(canonical({f:req[f] for f in fields})).hexdigest(), k)
    ranks=[]
    for trial in req['designs']:
        counts = Counter(observe(m,trial) for m in live)
        split = sum(observe(m,trial)!=observe(n,trial)
                    for idx,m in enumerate(live) for n in live[idx+1:])
        ranks.append((max(counts.values()), -split, trial['id'], len(counts)))
    require(sorted(ranks)==[(r['worst'],-r['separated'],r['id'],r['buckets'])
                            for r in d['designs']], 'design ranking')
    require(d['reality']=='unverified' and d['status']=='ambiguous', 'scope')


def run(exe, op, raw, status):
    p=subprocess.run([exe,op],input=raw,capture_output=True,timeout=20)
    require(p.returncode==status, f'{op} exit code {p.returncode}')
    return json.loads(p.stdout)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--bin', type=Path, help='explicit path to a trusted local binary')
    args=parser.parse_args()
    for op, checker in [('program',check_program),('identify',check_identify)]:
        expected=load(op+'.expected.json')
        checker(expected['data'])
        print(op, 'independent fixture calculation passed')
        if args.bin:
            exe=str(args.bin.resolve(strict=True))
            got=run(exe,op,(EX/(op+'.json')).read_bytes(),0)
            require(canonical(got)==canonical(expected),op+' snapshot mismatch')
            print(op, 'native output matches snapshot')
    if args.bin:
        forbidden=load('program.json')
        forbidden['program']='T'
        altered=load('identify.json')
        altered['observations'][0]['values'][1]=0
        for op,raw in [('program',canonical(forbidden)),('identify',canonical(altered)),
                       ('program',b'{"a":1,"a":2}'),('identify',b' ' * 32769)]:
            require(run(exe,op,raw,2)['ok'] is False, 'negative control accepted')
        print('Four negative controls rejected')


if __name__ == '__main__':
    main()
