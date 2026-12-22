from pathlib import Path
import json,csv,statistics as st,datetime,subprocess as sp
rows=[json.loads(l) for l in open('reports/runs.jsonl')]
def csvfile(name,data):
 f=open('reports/'+name+'.csv','w');w=csv.DictWriter(f,fieldnames=list(dict.fromkeys(k for r in data for k in r)));w.writeheader();w.writerows(data);f.close()
csvfile('performance',rows)
final={r['case']:r for r in rows if r['case'].isdigit()}
stress=[r for r in rows if not r['case'].isdigit()]
cases=[]
for k in dict.fromkeys(r['case'] for r in stress):
 a=[r for r in stress if r['case']==k];d=dict(case=k,runs=len(a),passed=sum(r['exit']==0 and r['callbacks']==300 for r in a))
 for m in ['wall_s','fps_actual','rss_bytes_peak','cpu_percent_mean','p95_ms']:
  v=[r[m] for r in a if m in r]
  if v:
   for fn in [min,st.median,max]:d[m+'_'+fn.__name__]=fn(v)
 cases.append(d)
csvfile('stress',cases)
def total(group,k='wall_s'):return sum(r[k] for r in group)
def nums(t):return f'{t:.3f}'
film=list(final.values())
summary=dict(final_chapter_wall_s=total(film),final_export_s=total(film,'export_s'),film_actual_fps=total(film,'callbacks')/total(film),film_sampled_peak_rss=max(r['rss_bytes_peak'] for r in film),all_formal_wall_s=total(rows),stress_wall_s=total(stress),stress_callbacks=total(stress,'callbacks'),passes=len(stress),render_errors=sum(bool(r['exit']) for r in rows),all_job_count=len(rows),sources={str(p):len(p.read_text().splitlines()) for pattern in ['src/*.rs','*.py','*.sh'] for p in Path('.').glob(pattern)},observed_until=datetime.datetime.now(datetime.timezone.utc).isoformat())
Path('reports/summary.json').write_text(json.dumps(summary,indent=2))
print(summary)
with open('reports/tables.md','w') as f:
 print('|Chapter|Seconds on screen|Wall s|Frames/s offline|P95 callback ms|Peak RSS GiB|\n|---|---:|---:|---:|---:|---:|',file=f)
 for i,line in enumerate(open('storyboard.txt'),1):
  d,title,*_=line.split('|');r=final[str(i)];print(f"|{i}. {title}|{d}|{r['wall_s']:.3f}|{r['fps_actual']:.1f}|{r['p95_ms']:.2f}|{r['rss_bytes_peak']/2**30:.2f}|",file=f)
 print('\n|Case|Passed|Median wall s|Range s|Median fps|Median peak RSS GiB|\n|---|---:|---:|---:|---:|---:|',file=f)
 for r in cases:print(f"|{r['case']}|{r['passed']}|{r['wall_s_median']:.3f}|{r['wall_s_min']:.3f}–{r['wall_s_max']:.3f}|{r['fps_actual_median']:.1f}|{r['rss_bytes_peak_median']/2**30:.2f}|",file=f)
