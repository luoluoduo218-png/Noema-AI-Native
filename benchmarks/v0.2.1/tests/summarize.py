import json,csv,statistics as st,math
from pathlib import Path
def write(path,rows):
 with open(path,'w') as f:
  w=csv.DictWriter(f,fieldnames=rows[0]);w.writeheader();w.writerows(rows)
def quant(a,x):return sorted(a)[math.ceil(len(a)*x)-1]
rows=[]
for file in sorted(Path('data').glob('*.json')):
 d=json.loads(file.read_text())
 if not isinstance(d,dict) or 'samples' not in d:continue
 name=file.stem
 samples=d['samples'][1:] or d['samples']
 cpu=[s[1] for s in samples];rss=[s[2]/1048576 for s in samples]
 r=dict(name=name,exit=d['exit'],wall_s=d['wall'],fps=int(d['command'][4]),width=int(d['command'][3]),start_epoch_s=d['start'],cpu_mean_pct=st.mean(cpu),cpu_max_pct=max(cpu),rss_mean_MiB=st.mean(rss),rss_peak_MiB=max(rss),temp_sample_max_B=max(s[3] for s in samples),output_B=d['bytes'],gpu_pct='N/A',energy_J='N/A',gpu_memory='N/A',encoding_s='N/A',persistent_cache_B=0)
 a=file.with_suffix('.csv')
 if a.exists() and a.stat().st_size>60:
  f=[list(map(float,row)) for row in list(csv.reader(open(a)))[1:]]
  if f:
   durations=[(t[2]+t[3])*1000 for t in f]
   r.update(frames=len(f),init_s=float(file.with_suffix('.log').read_text().split()[1]),first_rgba_s=next(t[4] for t in f if t[0]==0),offline_fps=len(f)/d['wall'],wall_ms_per_frame=d['wall']*1000/len(f),worker_mean_ms=st.mean(durations),worker_median_ms=st.median(durations),worker_p95_ms=quant(durations,.95),worker_p99_ms=quant(durations,.99),math_scene_worker_s=sum(t[2] for t in f),drawing_worker_s=sum(t[3] for t in f))
 rows.append(r)
rows.sort(key=lambda d:-len(d))
write('performance.csv',rows)
groups={}
for row in rows:
 if '_' in row['name'] and row['exit']==0:groups.setdefault(row['name'].split('_')[0],[]).append(row)
summary=[]
for k,v in sorted(groups.items()):
 w=[e['wall_s'] for e in v]
 summary.append(dict(workload=k,runs=len(w),median_s=st.median(w),minimum_s=min(w),maximum_s=max(w),median_offline_fps=300/st.median(w),max_rss_MiB=max(e['rss_peak_MiB'] for e in v)))
write('stress-summary.csv',summary)
for prefix in ['master','repeat']:
 a=[e for e in rows if e['name'].startswith(prefix)]
 if a: print(prefix,len(a),sum(e['wall_s'] for e in a),max(e['rss_peak_MiB'] for e in a))
print('Total process wall seconds for measured attempts',sum(r['wall_s'] for r in rows))
