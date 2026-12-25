import psutil,time,json,os,sys,subprocess as sp,pathlib as pl,signal
P=pl.Path
def run(tag,args,limit=3600):
 start=time.time(); out=P('benchmarks/logs/'+tag); data=open('benchmarks/raw-data/'+tag+'.jsonl','a')
 def emit(**kw):print(json.dumps(dict(utc=time.time(),elapsed=time.time()-start,**kw)),file=data,flush=True)
 emit(cmd=args,limit=limit)
 with open(out,'a') as log:
  p=psutil.Popen(args,stdout=log,stderr=log,start_new_session=True); procs={}
  while p.poll()==None:
   try:
    group=[p]+p.children(recursive=True);cpu=rss=0
    for a in group:
     with a.oneshot():
      cpu+=procs.setdefault(a.pid,a).cpu_percent();rss+=a.memory_info().rss
    emit(cpu=cpu,rss=rss,free=psutil.disk_usage('.').free)
   except psutil.Error:pass
   if time.time()-start>limit:os.killpg(p.pid,signal.SIGTERM);break
   try:p.wait(.4)
   except psutil.TimeoutExpired:pass
  emit(exit=p.wait());data.close();return p.returncode
if __name__=='__main__':sys.exit(run(sys.argv[1],sys.argv[2:]))
