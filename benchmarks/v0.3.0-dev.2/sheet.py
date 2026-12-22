import subprocess as sp,sys
from PIL import Image
for name in sys.argv[1:]:
 i=int(name.split('/')[-1].split('.')[0]);d=int(open('storyboard.txt').readlines()[i-1].split('|')[0]);w=480;h=270
 a=sp.check_output(['./ffmpeg','-loglevel','error','-i',name,'-vf',f'fps=5/{d},scale={w}:{h}','-pix_fmt','rgb24','-f','rawvideo','-'])
 im=Image.frombytes('RGB',(w,h*5),a);im.save(name+'.png')
