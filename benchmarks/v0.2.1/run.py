import time,os,sys,subprocess as sp,psutil,json,pathlib,signal
from pathlib import Path
length=[0,60,70,50,120,75,60,85,110,30]
def run(k,n,w,f,d,name):
 path=Path(f'output/{name}.mp4')
 if Path('data/'+name+'.json').exists() and path.exists():return
 a=time.time()
 cmd=['./ocean',k,str(n),str(w),str(f),str(d),name]
 samples=[];past={}
 with open('data/'+name+'.log','w') as log:
  proc=sp.Popen(cmd,start_new_session=True,stdout=log,stderr=log)
  root=psutil.Process(proc.pid)
  timeout=False
  while proc.poll() is None:
   ram=cpu=0
   try:
    for pr in [root]+root.children(recursive=True):
     try:
      pp=past.setdefault(pr.pid,pr)
      ram+=pp.memory_info().rss
      cpu+=pp.cpu_percent()
     except psutil.Error:pass
   except psutil.Error:pass
   samples.append([time.time()-a,cpu,ram,sum(x.stat().st_size for x in Path('output').glob('.tmp*') if x.exists())])
   if time.time()-a>(1200 if k=='film' else 180):
    os.killpg(proc.pid,signal.SIGKILL);timeout=True
   time.sleep(.1)
 data=dict(start=a,wall=time.time()-a,exit=proc.returncode,timeout=timeout,command=cmd,samples=samples,bytes=path.stat().st_size if path.exists() else 0)
 Path('data/'+name+'.json').write_text(json.dumps(data))
 msg=f"{name} exit {proc.returncode}, {time.time()-a:.2f} s"
 print(msg,flush=True)
 with open("PROGRESS.md","a") as f:f.write('\n- '+msg)
if __name__=='__main__':
 if sys.argv[1]=='stress':
  jobs=[(k,n) for k,v in dict(A=[100,500,1000,2000,5000],B=[1000,10000,50000,100000],C=[32,64,128,256,512],D=[1000,10000,50000,100000],E=[1],F=[256,512,1024],G=[10,50,100,200]).items() for n in v]
  for i in range(3):
   for k,n in jobs[i*9:]+jobs[:i*9]:run(k,n,1920,60,5,f'{k}{n}_{i+1}')
 else:
  for i in list(map(int,sys.argv[2:])) or range(1,10):
   mode=sys.argv[1];run('film',i,640 if mode=='preview' else 1920,3 if mode=='preview' else 30,length[i],f'{mode}{i}')
