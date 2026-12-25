"""Recompute the Fourier comparison from committed records with Python 3.10+."""
import csv
import json
import sys
from datetime import datetime
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parent
RUN = ROOT / 'benchmarks/fourier-0.5.2'
BASE = ROOT / 'comparison-data'


def rows(path):
    with path.open(encoding='utf-8-sig') as f:
        return list(csv.DictReader(f))


def load(path):
    return json.loads(path.read_text(encoding='utf-8'))


def usage(folder, csv_name):
    record = load(folder / 'tokens.json')
    events = rows(folder / csv_name)
    assert len(events) == record['records']
    u = record['usage']
    for key, count in u.items():
        assert sum(int(x[key]) for x in events) == count
    assert u['total_tokens'] == u['input_tokens'] + u['output_tokens']
    uncached = u['input_tokens'] - u['cached_input_tokens']
    assert uncached == record['uncached_input_tokens']
    start, end = (datetime.fromisoformat(record[k].replace('Z', '+00:00'))
                  for k in ('start', 'end'))
    return [u['output_tokens'], uncached, uncached + u['output_tokens'],
            u['cached_input_tokens'], u['total_tokens'], (end - start).total_seconds()]


def compare():
    n = {r['tag']: r for r in rows(RUN / 'performance.csv')}
    m = {r['key']: r for r in rows(BASE / 'performance.csv')}
    checks = load(RUN / 'math.json')
    assert len(checks) == 54 and all(x['passed'] for x in checks.values())
    scan = load(RUN / 'continuity.json')
    assert scan['decoded'] == scan['hashes'] == 19800
    assert not scan['duplicates'] and not scan['pts_errors']
    film = n['film']
    assert int(film['frames']) == 19800 and film['exit'] == '0'
    chapters = [r for r in rows(RUN / 'chapters.csv') if r['tag'] == 'film']
    assert len(chapters) == 9
    times = []
    for i, ch in enumerate(chapters, 1):
        ref = m[f'{i}-full']
        assert int(ch['frames']) == int(ref['frames'])
        times.append([i, ch['chapter'], int(ch['frames']), float(ch['elapsed_s']),
                      float(ref['total']), float(ref['rss_peak_MiB'])])
    assert sum(r[2] for r in times) == 19800
    nt, mt = float(film['seconds']), sum(r[4] for r in times)
    labels = ['Output tokens', 'Uncached input', 'Uncached input + output',
              'Cached input', 'Total tokens', 'Production turn (s)',
              'Recorded export (s)', 'Offline frames/s', 'Peak RSS (MiB)']
    new = usage(RUN, 'events.csv') + [nt, 19800 / nt, float(film['rss_peak_mib'])]
    old = usage(BASE, 'manim-events.csv') + [mt, 19800 / mt, max(r[5] for r in times)]
    production = [[k, a, b, 100 * (a / b - 1)] for k, a, b in zip(labels, new, old)]
    samples = {r['case'].upper(): r for r in rows(RUN / 'stress.csv')}
    paired = []
    for row in rows(BASE / 'stress.csv'):
        k = row['case']
        a = [n[f'{k.lower()}-{j}'] for j in range(3)]
        b = [m[f'{k}-{j}'] for j in ('cold', 'warm1', 'warm2')]
        assert all(int(r['frames']) == 300 for r in a+b)
        assert all(r['exit'] == '0' for r in a)
        x = [float(r['seconds']) for r in a]
        y = [float(r['total']) for r in b]
        u, v = median(x), median(y)
        assert u == float(samples[k]['median_s']) and v == float(row['median_s'])
        paired.append([k, u, v, v/u, min(x), max(x), min(y), max(y)])
    assert len(paired) == 26 and set(samples) - {p[0] for p in paired} == {'E2'}
    return production, times, paired


def table(name, headers, entries):
    import io
    f = io.StringIO()
    writer = csv.writer(f, lineterminator='\n')
    writer.writerow(headers.split(','))
    writer.writerows(entries)
    path = RUN / name
    if '--write' in sys.argv:
        path.write_text(f.getvalue(), encoding='utf-8')
    else:
        actual = rows(path)
        assert len(actual) == len(entries)
        for row, data in zip(actual, entries):
            for key, value in zip(headers.split(','), data):
                if isinstance(value, str):
                    assert row[key] == value
                else:
                    assert abs(float(row[key]) - value) < 1e-7


if __name__ == '__main__':
    production, times, paired = compare()
    table('production-comparison.csv', 'metric,noema_052,manim_0221,noema_delta_pct', production)
    table('chapter-comparison.csv', 'chapter,name,frames,noema_stream_s,manim_job_s,manim_rss_peak_mib', times)
    table('comparison.csv', 'case,noema_median_s,manim_median_s,manim_over_noema,noema_min_s,noema_max_s,manim_min_s,manim_max_s', paired)
    for k, a, b, change in production:
        print(f'{k:28} {a:14,.3f} {b:14,.3f} {change:+.2f}%')
    print('Noema stream total', sum(r[3] for r in times))
    print('Lower Noema medians', sum(r[1] < r[2] for r in paired), '/', len(paired))
    print('Lower Manim medians', [r[0] for r in paired if r[2] < r[1]])
    x, y = (sum(r[i] for r in paired) for i in (1, 2))
    print(f'Sums {x:.3f} and {y:.3f} seconds, reduction {1-x/y:.2%}')
