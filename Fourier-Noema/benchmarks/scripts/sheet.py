import subprocess as sp,sys
from PIL import Image
from run import lens
mode=sys.argv[1];ids=sys.argv[2:];w=int(sys.argv[1]=='preview')*64+320
out=Image.new('RGB',(w*len(ids),w*9//16*5))
for i,k in enumerate(ids):
 for j in range(5):
  t=lens[int(k)-1]*(.1+.2*j);file=f'comparison/screenshots/{mode}{k}-{j}.png'
  sp.run(['ffmpeg','-loglevel','error','-y','-ss',str(t),'-i',f'noema/{"scenes" if mode=="preview" else "output"}/{mode}{k}.mp4','-frames:v','1',file],check=True)
  out.paste(Image.open(file).resize((w,w*9//16)),(i*w,j*w*9//16))
out.save(mode+''.join(ids)+'.jpg',quality=93)
