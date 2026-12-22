from pathlib import Path
from PIL import Image
import av
def take(file,t,w):
 with av.open(file) as a:
  st=a.streams.video[0];a.seek(int(t/st.time_base),stream=st)
  for f in a.decode(st):
   if f.time>=t:return f.to_image().resize((w,w*9//16))
s=Image.new('RGB',(1440,4*270))
for i,(c,t) in enumerate([(1,3),(3,45),(4,29),(4,90),(4,103),(4,118.5),(5,31),(5,55),(7,79),(8,38),(8,64),(9,27.5)]):
 f=take(f'noema/output/final{c}.mp4',t,480);s.paste(f,(i%3*480,i//3*270))
s.save('comparison/screenshots/focus.jpg',quality=95)
s=Image.new('RGB',(1280,4*360))
for i,(c,t) in enumerate([('A5000',3),('B100000',3),('C512',.5),('D100000',3),('E1',.5),('E1',4.5),('F1024',1.5),('G200',2)]):
 f=take(f'noema/tests/{c}-1.mp4',t,640);s.paste(f,(i%2*640,i//2*360))
s.save('comparison/screenshots/stress.jpg',quality=93)
