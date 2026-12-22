import subprocess as sp,sys,time,json,re,csv
from pathlib import Path
from run import length
def ff(*args):
 return sp.run(['ffmpeg','-hide_banner','-loglevel','error','-y',*map(str,args)],check=True)
def stamp(t):return f'{t//3600:02}:{(t//60)%60:02}:{t%60:02},000'
def assemble():
 start=time.time()
 listfile=Path('output/parts.txt')
 listfile.write_text(''.join(f"file 'master{i}.mp4'\nduration {length[i]}.000\n" for i in range(1,10)))
 rows=[l.split('\t') for l in Path('source/story.tsv').read_text().splitlines()]
 offsets=[sum(length[:int(i)])+int(s) for i,s,h,c in rows]+[660]
 Path('output/Fourier.en.srt').write_text(''.join(f'{i+1}\n{stamp(offsets[i])} --> {stamp(offsets[i+1])}\n{r[3]}\n\n' for i,r in enumerate(rows)))
 meta=';FFMETADATA1\ntitle=The Magic of Fourier | How Can Rotating Circles Draw the World?\n'
 for i in range(1,10):
  title=next(r[2] for r in rows if int(r[0])==i)
  meta+=f'[CHAPTER]\nTIMEBASE=1/30\nSTART={30*sum(length[:i])}\nEND={30*sum(length[:i+1])}\ntitle={title}\n'
 Path('output/chapters.txt').write_text(meta)
 ff('-f','concat','-safe',1,'-i',listfile,'-i','output/chapters.txt','-map','0:v','-map_metadata','1','-map_chapters','1','-c','copy','-movflags','+faststart','output/Fourier.mp4')
 Path('data/assembly.json').write_text(json.dumps({'wall':time.time()-start,'size':Path('output/Fourier.mp4').stat().st_size}))
def highlights():
 ff('-i','output/Fourier.mp4','-vf',r"select=between(t\,140\,154.98)+between(t\,240\,299.98)+between(t\,331\,347.98)+between(t\,449\,477.98)+between(t\,568\,598.98),setpts=N/30/TB",'-c:v','libx264','-preset','fast','-crf','16','-movflags','faststart','output/Highlights.mp4')
def examine():
 import numpy as np
 times=[[3,15,27,43,57],[5,23,36,53,68],[4,11,26,34,48],[12,28,76,106,119],[5,23,39,50,64],[4,12,27,38,52],[10,23,37,53,81],[4,29,53,71,96],[2,8,16,19,26]]
 points=[30*(sum(length[:i+1])+s) for i,ts in enumerate(times) for s in ts]
 Path('review/times.json').write_text(json.dumps(times))
 sel='+'.join('eq(n\\,'+str(x)+')' for x in points)
 args=['ffmpeg','-v','error','-y','-i','output/Fourier.mp4','-filter_complex',f'[0:v]split=2[a][b];[a]select={sel}[still];[b]scale=192:108:flags=area,format=gray[motion]','-map','[still]','-fps_mode','passthrough','-q:v','2','review/frame%02d.jpg','-map','[motion]','-fps_mode','passthrough','-f','rawvideo','-']
 p=sp.Popen(args,stdout=sp.PIPE)
 prev=None; scores=[]
 with open('review/motion.csv','w') as f:
  f.write('frame,seconds,mean_luma,delta,plot_delta,black\n')
  while True:
   b=p.stdout.read(192*108)
   if not b:break
   v=np.frombuffer(b,dtype='uint8').reshape(108,192).astype('int16')
   if prev is None:prev=v
   diff=abs(v-prev);prev=v
   r=(len(scores),len(scores)/30,v.mean(),diff.mean(),diff[16:90,2:132].mean(),int(v.max()<15))
   scores.append(r);f.write(','.join(map(str,r))+'\n')
 assert p.wait()==0 and len(scores)==19800
 a=np.array(scores)
 out=[]
 for i in range(1,10):
  b=a[sum(length[:i])*30:sum(length[:i+1])*30]
  out.append(dict(chapter=i,frames=len(b),black=int(b[:,5].sum()),equal_thumbnails=int((b[:,3]==0).sum()),plot_motion_fraction=float((b[:,4]>.025).mean()),largest_change_at=float(b[b[:,3].argmax(),1])))
 Path('review/checks.json').write_text(json.dumps(out,indent=2))
 for i in range(3):
  ff('-start_number',i*15+1,'-i','review/frame%02d.jpg','-vf','scale=360:202,tile=3x5','-frames:v','1',f'review/sheet{i}.jpg')
def stress():
 with open('data/decode.csv','w') as f:
  f.write('file,frames,status\n')
  for m in sorted(Path('output').glob('[A-G]*_?.mp4')):
   r=sp.run(['ffmpeg','-v','error','-xerror','-i',m,'-map','0:v','-progress','pipe:1','-f','null','-'],capture_output=True,text=True)
   count=re.findall('frame=(\\d+)',r.stdout)
   f.write(f'{m.name},{count[-1] if count else 0},{r.returncode}\n');f.flush()
if __name__=='__main__':
 for action in sys.argv[1:]:globals()[action]()
