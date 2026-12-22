from pathlib import Path
import json,struct,subprocess as sp
from PIL import Image
from io import BytesIO
def u(b,k):return struct.unpack_from('>I',b,k)[0]
result={}
for p in sorted(Path('tests').glob('*.mp4')):
 b=p.read_bytes()
 i=b.rindex(b'stsz');count=u(b,i+12)
 i=b.rindex(b'stts');runs=[(u(b,i+12+8*k),u(b,i+16+8*k)) for k in range(u(b,i+8))]
 i=b.rindex(b'mdhd');scale=u(b,i+16)
 i=b.rindex(b'tkhd');w,h=u(b,i+80)>>16,u(b,i+84)>>16
 result[p.name]=dict(frames=count,width=w,height=h,time_scale=scale,sample_runs=runs,seconds=sum(a*b for a,b in runs)/scale)
 assert count==300 and runs==[(300,scale//60)] and (w,h)==(1920,1080),result[p.name]
Path('reports/stress-media.json').write_text(json.dumps(result,indent=2))
print(len(result),'verified')
times=[float(x.split('black_start:')[1].split()[0]) for x in json.load(open('reports/video.json'))['black']]
out=Image.new('RGB',(960,180*((len(times)+2)//3)))
for j,t in enumerate(times):
 b=sp.check_output(['./ffmpeg','-loglevel','error','-ss',str(t),'-i','output/Fourier-Analysis.mp4','-frames:v','1','-vf','scale=320:180','-f','image2pipe','-vcodec','png','-'])
 out.paste(Image.open(BytesIO(b)),(320*(j%3),180*(j//3)))
out.save('screens/dark.png')
