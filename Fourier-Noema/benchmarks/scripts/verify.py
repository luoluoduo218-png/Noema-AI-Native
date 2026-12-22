import av,sys,json,hashlib
from pathlib import Path
import numpy as np
from PIL import Image
def scan(p,n,fps,full=False):
 c=av.open(str(p));s=c.streams.video[0];s.thread_type='AUTO'
 assert (s.width,s.height,s.average_rate,len(c.streams.audio))==(1920,1080,fps,0)
 prev=None;pts=[];rows=[];dups=[];black=[];h=hashlib.sha256()
 for i,f in enumerate(c.decode(s)):
  if f.pts*f.time_base*fps!=i:pts.append(i)
  if full:
   a=f.to_ndarray(format='yuv420p');h.update(a)
   if prev is not None and np.array_equal(a,prev):dups.append(i)
   if a[:1080].max()<=24:black.append(i)
   if prev is not None:
    delta=np.abs(a[128:960:5,60:1860:5].astype('int16')-prev[128:960:5,60:1860:5])
    rows.append((i,delta.mean(),(delta>6).mean(),delta.max()))
   prev=a
 c.close()
 if full:np.savetxt('benchmarks/results/motion.csv',rows,delimiter=',',header='frame,mean_luma_change,share_over_6,max',fmt=['%d','%.7f','%.7f','%d'])
 res=dict(path=str(p),frames=i+1,fps=fps,size=p.stat().st_size,pts_error=pts,duplicate=dups if full else None,black=black if full else None,sha256=hashlib.sha256(p.read_bytes()).hexdigest(),decoded=h.hexdigest() if full else None)
 assert not pts and i+1==n,(p,i,pts[:3])
 print(p,i+1,len(dups),black[:10],flush=True)
 return res
if __name__=='__main__':
 if sys.argv[1]=='film':
  r=scan(Path('noema/output/Fourier-Analysis.mp4'),19800,30,True)
  json.dump(r,open('reports/video.json','w'),indent=2)
 elif sys.argv[1]=='tests':
  rows=[scan(p,300,60) for p in sorted(Path('noema/tests').glob('*.mp4'))];assert len(rows)==78;json.dump(rows,open('reports/tests.json','w'),indent=2)
 else:json.dump(scan(Path('comparison/highlights/Noema.mp4'),4500,30),open('reports/highlights.json','w'),indent=2)
