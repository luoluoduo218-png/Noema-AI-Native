from pathlib import Path

root=Path('shared/subtitles')
dur=[60,70,50,120,75,60,85,110,30];cues=[]
for l in (root/'cues.txt').read_text().splitlines():
 if l.isdigit():off=sum(dur[:int(l)-1])
 else:
  t,txt=l.split(' ',1);cues.append((off+int(t),txt))
def ts(t):return f'00:{t//60:02}:{t%60:02},000'

with open(root/'en.srt','w') as f:
 for i,(t,txt) in enumerate(cues):
  end=(cues+[(660,'')])[i+1][0]
  print(i+1,ts(t)+' --> '+ts(end),txt,'',sep='\n',file=f)
