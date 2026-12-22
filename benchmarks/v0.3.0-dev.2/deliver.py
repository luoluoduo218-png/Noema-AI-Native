from pathlib import Path
import subprocess as sp,hashlib,json,time,sys
from PIL import Image
start=time.monotonic()
book=[l.split('|') for l in Path('storyboard.txt').read_text().splitlines()]
def stamp(t):
 m,s=divmod(round(1000*t),60000)
 return f'00:{m:02}:{s//1000:02},{s%1000:03}'
subs=[];idx=[];clock=0;chapters=[';FFMETADATA1',"title=Fourier's Magic | From Rotating Circles to the Heat Equation"]
for i,(d,title,*cues) in enumerate(book,1):
 d=int(d);chapters+=['[CHAPTER]','TIMEBASE=1/1000','START='+str(clock*1000),'END='+str(1000*(d+clock)),'title='+title]
 for k,cue in enumerate(cues):
  a=stamp(clock+k*d/len(cues));b=stamp(clock+(k+1)*d/len(cues));subs.append(f'{len(subs)+1}\n{a} --> {b}\n{cue}\n')
 idx.append(f"file 'output/{i}.mp4'")
 clock+=d
Path('subtitles.en.srt').write_text('\n'.join(subs))
Path('chapters.txt').write_text('\n'.join(chapters)+'\n')
Path('concat.txt').write_text('\n'.join(idx)+'\n')
def ff(*args):
 sp.run(['./ffmpeg','-loglevel','error','-y',*map(str,args)],check=True)
movie='output/Fourier-Analysis.mp4'
ff('-f','concat','-safe','0','-i','concat.txt','-i','chapters.txt','-map_metadata','1','-map_chapters','1','-c','copy','-movflags','+faststart',movie)
print('Remux seconds',time.monotonic()-start,flush=True)
Path('screens').mkdir(exist_ok=True)
for i,(d,*_) in enumerate(book,1):
 path=f'output/{i}.mp4'
 picks=[int(int(d)*30*(j+.5)/5) for j in range(5)]
 ff('-i',path,'-vf','select='+'+'.join('eq(n\\,'+str(x)+')' for x in picks),'-fps_mode','passthrough',f'screens/{i}-%d.png')
 # Consecutive motion samples near the middle of each chapter
 ff('-ss',int(d)/2,'-i',path,'-vf','scale=320:180,tile=4x3','-frames:v',1,f'screens/motion-{i}.png')
sp.run([sys.executable,'sheet.py',*[f'output/{i}.mp4' for i in range(1,10)]],check=True)
sp.run(['./ffmpeg','-hide_banner','-i',movie,'-vf','blackdetect=d=0.05:pix_th=0.05','-an','-f','framehash','-y','logs/frames.sha256'],stderr=open('logs/decode.txt','w'),check=True)
frames=[l.strip().split(',') for l in open('logs/frames.sha256') if not l.startswith('#')]
dup=[j for j in range(1,len(frames)) if frames[j][-1]==frames[j-1][-1]]
stats=dict(frames=len(frames),fps=30,duration_s=len(frames)/30,continuous=all(int(l[2])==i for i,l in enumerate(frames)),adjacent_equal=dup,bytes=Path(movie).stat().st_size,sha256=hashlib.file_digest(open(movie,'rb'),'sha256').hexdigest(),black=[l.strip() for l in open('logs/decode.txt') if 'black_start' in l],delivery_and_review_s=time.monotonic()-start)
Path('reports/video.json').write_text(json.dumps(stats,indent=2))
print(stats)
assert len(frames)==19800 and stats['continuous']
