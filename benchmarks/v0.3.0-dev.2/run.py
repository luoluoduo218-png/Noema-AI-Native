import os,time,subprocess as sp,sys,psutil,json,pathlib,statistics as st,signal,datetime
from pathlib import Path
os.environ['PATH']=os.getcwd()+':'+os.environ['PATH']
def now():return datetime.datetime.now(datetime.timezone.utc).isoformat()
def run(i,r):
 test=not i.isnumeric()
 tag=i+'-'+str(r) if test else i
 file=('tests/' if test else 'output/')+tag+'.mp4'
 stem='logs/'+tag
 cmd=['target/release/fourier',i,'1920','60' if test else '30',file]
 with open(stem+'.csv','w') as f,open(stem+'.json','w') as g,open(stem+'.samples','w') as h:
  date=now();t=time.monotonic();proc=sp.Popen(cmd,stdout=g,stderr=f,start_new_session=True);root=psutil.Process(proc.pid);samples=[];pool={};timeout=False
  while proc.poll()==None:
   dt=time.monotonic()-t
   if dt>(180 if test else 1800):
    os.killpg(proc.pid,signal.SIGKILL);timeout=True;proc.wait();break
   try:
    items=[pool.setdefault(p.pid,p) for p in [root]+root.children(recursive=True)]
    rss=sum(p.memory_info().rss for p in items);cpu=sum(p.cpu_percent() for p in items)
    samples.append((rss,cpu));print(dt,rss,cpu,file=h)
   except psutil.Error:pass
   time.sleep(.1)
  elapsed=time.monotonic()-t
 frames=[list(map(float,l.strip().split(',')[2:])) for l in open(stem+'.csv') if l.startswith('frame,')]
 ms=sorted((x+y)*1000 for x,y,z in frames) or [0]
 data=dict(start=date,case=i,pass_id=r,wall_s=elapsed,exit=proc.returncode,timeout=timeout,callbacks=len(frames),fps_actual=len(frames)/elapsed,bytes=Path(file).stat().st_size if Path(file).exists() else 0)
 if samples:
  for key,vals in zip(['rss_bytes','cpu_percent'],zip(*samples)):
   data[key+'_mean']=st.mean(vals);data[key+'_peak']=max(vals)
 if frames:data.update(mean_ms=st.mean(ms),median_ms=st.median(ms),p95_ms=ms[int(.95*len(ms))],p99_ms=ms[int(.99*len(ms))],update_s=sum(a for a,b,c in frames),draw_s=sum(b for a,b,c in frames))
 if not proc.returncode:data.update(json.load(open(stem+'.json')))
 print(json.dumps(data),file=open('reports/runs.jsonl','a'),flush=True)
 print(now(),tag,proc.returncode,elapsed,flush=True)
 print(f"\n{now()} {file} exit {proc.returncode}, {len(frames)} callbacks, {elapsed:.3f} wall seconds. See {stem}.*",file=open('PROGRESS.md','a'))
if sys.argv[1]=='extra':
 for k in ['E2','E3']:
  for r in range(1,4):run(k,r)
elif sys.argv[1]=='corrected':
 for r in range(1,4):run('E3',r)
elif sys.argv[1]=='stress':
 cases=[k+str(n) for k,ns in dict(A=[100,500,1000,2000,5000],B=[1000,10000,50000,100000],C=[32,64,128,256,512],D=[1000,10000,50000,100000],E=[1],F=[256,512,1024],G=[10,50,100,200]).items() for n in ns]
 for r in range(1,4):
  for i in cases[::(-1 if r==2 else 1)]:run(i,r)
else:
 for i in sys.argv[1:]:run(i,1)
