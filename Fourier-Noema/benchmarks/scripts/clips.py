from pathlib import Path
import av
from PIL import Image
sets=[(1,41),(2,56),(3,32),(4,104),(5,48),(6,33),(7,74),(8,64),(9,23)]
sheet=Image.new('RGB',(6*256,144*9))
for j,(k,t) in enumerate(sets):
 c=av.open(f'noema/output/final{k}.mp4');s=c.streams.video[0];c.seek(int(t/s.time_base),stream=s)
 out=av.open(f'comparison/screenshots/clip{k}.mp4','w')
 stream=out.add_stream('libx264',rate=30);stream.width=640;stream.height=360;stream.pix_fmt='yuv420p'
 for f in c.decode(s):
  i=int(round(f.time*30))-t*30
  if i<0:continue
  if i>=60:break
  if i%10==0:sheet.paste(f.to_image().resize((256,144)),(256*(i//10),j*144))
  small=f.reformat(640,360,format='yuv420p');small.pts=i;small.time_base=stream.codec_context.time_base if i else __import__('fractions').Fraction(1,30)
  for packet in stream.encode(small):out.mux(packet)
 for packet in stream.encode():out.mux(packet)
 out.close();c.close()
sheet.save('comparison/screenshots/sequence.jpg',quality=93)
