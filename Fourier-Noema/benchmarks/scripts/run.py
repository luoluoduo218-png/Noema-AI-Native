import subprocess as sp,psutil,time,os,sys,json,hashlib,datetime
from pathlib import Path
import numpy as np
raw=Path('benchmarks/raw-data')
lens=[60,70,50,120,75,60,85,110,30]
def run(id,n,w,fps,count,name,file,timeout=180,offset=0,threads=5):
 base=raw/(name+'-'+str(time.time_ns()))
 cmd=['./fourier',str(id),str(n),str(w),str(fps),str(count),str(offset),str(threads)]
 enc=['ffmpeg','-hide_banner','-loglevel','error','-y','-f','rawvideo','-pix_fmt','rgba','-s',f'{w}x{w*9//16}','-r',str(fps),'-i','-','-threads','5','-c:v','libx264','-preset','veryfast','-crf','17','-pix_fmt','yuv420p','-movflags','+faststart',file]
 sig=hashlib.sha256(Path('fourier').read_bytes()).hexdigest()
 stamp=datetime.datetime.now(datetime.timezone.utc).isoformat()
 with open(str(base)+'.frames','w') as log,open(str(base)+'.encoder','w') as err:
  start=time.monotonic();p=sp.Popen(cmd,stdout=sp.PIPE,stderr=log);e=sp.Popen(enc,stdin=p.stdout,stderr=err);p.stdout.close()
  pp=[psutil.Process(i.pid) for i in [p,e]];samples=[];reason='ok';end=None
  for x in pp:x.cpu_percent()
  while True:
   dt=time.monotonic()-start
   if p.poll()!=None and end==None:end=dt
   if end!=None and e.poll()!=None:break
   if dt>timeout:
    reason='timeout';p.kill();e.kill();break
   vals=[]
   for proc in pp:
    try:vals.extend([proc.cpu_percent(),proc.memory_info().rss])
    except psutil.Error:vals.extend([0,0])
   samples.append([dt]+vals);time.sleep(.1)
  p.wait();e.wait();elapsed=time.monotonic()-start
 lines=Path(str(base)+'.frames').read_text().splitlines()
 data=np.array([[float(v) for v in l.split(',')] for l in lines if l.split(',')[0].isdigit() and len(l.split(','))==6])
 if reason=='ok' and (p.returncode or e.returncode or len(data)!=count):reason='error'
 ss=np.array(samples);np.savetxt(str(base)+'.resources',ss,delimiter=',',header='s,render_cpu,render_rss,encoder_cpu,encoder_rss')
 cpu=ss[:,1]+ss[:,3];mem=(ss[:,2]+ss[:,4])/2**20
 r=dict(name=name,utc=stamp,sha256=sig,cmd=cmd,encoder=enc,status=reason,frames=len(data),elapsed=elapsed,cpu_mean=cpu.mean(),cpu_peak=cpu.max(),rss_mean_MiB=mem.mean(),rss_peak_MiB=mem.max(),bytes=os.path.getsize(file) if os.path.isfile(file) else 0,encoder_tail=elapsed-end if end else None,init=lines[0].split(',')[-1] if lines else None,source=str(base))
 if len(data):
  work=1000*(data[:,2]+data[:,3])
  r.update(first=data[0,-1],fps=len(data)/elapsed,wall_ms=1000*elapsed/len(data),math_s=data[:,1].sum() or None,update_s=data[:,2].sum(),draw_s=data[:,3].sum(),pipe_s=data[:,4].sum(),work_mean=work.mean(),p50=np.median(work),p95=np.percentile(work,95),p99=np.percentile(work,99))
 Path(str(base)+'.json').write_text(json.dumps(r,indent=2))
 msg=f"{stamp} {name} {reason} {len(data)}/{count} {elapsed:.3f}s {file}"
 print(msg,flush=True);open('PROGRESS.md','a').write('\n'+msg+'\n')
 return reason
if __name__=='__main__':
 mode,*args=sys.argv[1:]
 if mode=='bench':
  cases=[(id,n) for id,ns in dict(A=[100,500,1000,2000,5000],B=[1000,10000,50000,100000],C=[32,64,128,256,512],D=[1000,10000,50000,100000],E=[1],F=[256,512,1024],G=[10,50,100,200]).items() if id in args[0] for n in ns]
  for k,order in enumerate([cases,cases[::-1],cases[len(cases)//2:]+cases[:len(cases)//2]],1):
   for id,n in order:
    name=f'{id}{n}-{k}';f=f'noema/tests/{name}.mp4'
    if not list(raw.glob(name+'-*.json')):run(id,n,1920,60,300,name,f)
 else:
  for a in args:
   i=int(a);preview=mode=='preview';fps=3 if preview else 30;w=640 if preview else 1920
   run(a,0,w,fps,lens[i-1]*fps,mode+a,f'noema/{"scenes" if preview else "output"}/{mode}{a}.mp4',1800)
