"""Review the English caption band at the midpoint of every cue."""
from pathlib import Path
from PIL import Image
import re,numpy as np,csv,av
srt=Path('shared/subtitles/en.srt').read_text().strip().split('\n\n')
def seconds(t):
 h,m,s=map(int,t.split(',')[0].split(':'))
 return h*3600+m*60+s
def frame(file,t):
 with av.open(str(file)) as c:
  v=c.streams.video[0];c.seek(int(t/v.time_base),stream=v)
  for f in c.decode(v):
   if f.time>=t-.0001:return f.to_ndarray(format='gray')
def crop(y):
 return y[976:1066,:]
def inspect():
 rows=[];last=0
 assert len(srt)==111
 sheet=Image.new('L',(960,len(srt)*45))
 for i,entry in enumerate(srt):
  number,times,text=entry.splitlines()
  a,b=map(seconds,times.split(' --> '))
  assert a==last and b>a and int(number)==i+1 and text.isascii() and re.search('[a-z]',text)
  last=b
  y=crop(frame('noema/output/Fourier-Analysis.mp4',(a+b)/2))
  h,w=np.where(y>135)
  assert len(h)>100 and min(w)>50 and max(w)<1870 and min(h)>1 and max(h)<88
  sheet.paste(Image.fromarray(y).resize((960,45)),(0,45*i))
  rows.append([i+1,a,b,min(w),max(w),min(h)+976,max(h)+976,text])
 assert last==660
 sheet.save('comparison/screenshots/captions.png')
 with open('reports/captions.csv','w') as out:
  writer=csv.writer(out);writer.writerow(['cue','start_s','end_s','left','right','top','bottom','caption']);writer.writerows(rows)
 print('Checked',len(rows),'cue midpoints and all cue boundaries.')
if __name__=='__main__':inspect()
