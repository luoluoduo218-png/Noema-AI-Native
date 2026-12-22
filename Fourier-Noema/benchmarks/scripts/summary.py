import csv,json,statistics as st,datetime
from pathlib import Path
from collections import defaultdict
from itertools import chain
raw=Path('benchmarks/raw-data');r=Path('reports')
def read(d):return [json.loads(i.read_text()) for i in sorted(d.glob('*.json'))]
rows=sorted(read(raw),key=lambda x:x['utc'])
baseline=read(Path("benchmarks/baseline/raw-data"))
def write(p,data):
 with p.open('w') as f:
  w=csv.DictWriter(f,list(dict.fromkeys(k for a in data for k in a)));w.writeheader();w.writerows([{k:('N/A' if v is None else v) for k,v in a.items()} for a in data])
write(r/'performance.csv',rows)
latest={a['name']:a for a in baseline+rows}
chapters=[latest[f'final{i}'] for i in range(1,10)]
groups=defaultdict(list)
for name,a in latest.items():
 if name[0] in 'ABCDEFG':groups[name.split('-')[0]].append(a)
summary=[]
for k in sorted(groups,key=lambda s:(s[0],int(s[1:]))):
 items=groups[k];assert len(items)==3
 m={'case':k}
 for f in ['elapsed','fps','wall_ms','work_mean','p50','p95','p99','rss_peak_MiB','cpu_mean','cpu_peak','first','bytes']:
  v=[a[f] for a in items];m.update({f+'_'+b:func(v) for b,func in [('min',min),('median',st.median),('max',max)]})
 summary.append(m)
write(r/'benchmarks.csv',summary);write(r/'chapters.csv',chapters)
def total(data):return dict(jobs=len(data),seconds=sum(a['elapsed'] for a in data),frames=sum(a['frames'] for a in data),peak_rss=max(a['rss_peak_MiB'] for a in data),cpu_mean=sum(a['cpu_mean']*a['elapsed'] for a in data)/sum(a['elapsed'] for a in data),cpu_peak=max(a['cpu_peak'] for a in data),rss_mean=sum(a['rss_mean_MiB']*a['elapsed'] for a in data)/sum(a['elapsed'] for a in data))
t={k:total(a) for k,a in [('selected',chapters),('current_jobs',rows),('preview',[a for a in rows if a['name'].startswith('preview')]),('formal',[a for a in rows if a['name'].startswith('final')]),('selected_stress_tests',sum(groups.values(),[]))]}
json.dump(t,open(r/'totals.json','w'),indent=2)
with open(r/'tables.md','w') as f:
 print('## English edition chapters\n\nChapter | Frames | Seconds | Frames/s | First frame (s) | Mean CPU % | Peak RSS (MiB) | P50 / P95 / P99 (ms)\n---|---:|---:|---:|---:|---:|---:|---:',file=f)
 for a in chapters:print('{name} | {frames} | {elapsed:.3f} | {fps:.1f} | {first:.3f} | {cpu_mean:.1f} | {rss_peak_MiB:.1f} | {p50:.2f} / {p95:.2f} / {p99:.2f}'.format(**a),file=f)
 print('\n## Stress tests, three runs of 300 frames per case\n\nCase | Median time and range (s) | Median frames/s | Median peak RSS (MiB) | Median P95 work time (ms)\n---|---:|---:|---:|---:',file=f)
 for a in summary:print('{case} | {elapsed_median:.3f} [{elapsed_min:.3f}, {elapsed_max:.3f}] | {fps_median:.1f} | {rss_peak_MiB_median:.1f} | {p95_median:.2f}'.format(**a),file=f)
