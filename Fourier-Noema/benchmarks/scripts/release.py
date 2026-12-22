"""Check distribution files and write a portable SHA-256 manifest."""
from pathlib import Path
import av,json,re,hashlib
from collections import Counter
from PIL import Image
exclude={'.git','.venv','.build','__pycache__','target'}
bad=re.compile(r'[\u2e80-\u30ff\u3400-\u9fff\uf900-\ufaff\uff01-\uffef\U00020000-\U000323af]')
def files():
 for p in sorted(Path('.').rglob('*')):
  if exclude.intersection(p.parts) or p.name in {'fourier','.DS_Store','SHA256SUMS'}:continue
  assert not bad.search(str(p)),p
  if p.is_file():yield p
def check(p):
 if p.suffix=='.mp4':
  with av.open(str(p)) as f:
   assert len(f.streams.video)==1 and not f.streams.audio and not f.streams.subtitles,p
   text=str(f.metadata)+str(f.streams.video[0].metadata)
 elif p.suffix in ('.png','.jpg'):
  with Image.open(p) as f:text=str(f.info);f.verify()
 elif p.suffix in ('.raw','.otf','.f64'):return
 else:text=p.read_text(encoding='utf-8')
 assert not bad.search(text),p
 assert '/Users'+'/' not in text,p
data=[p for p in files() if str(p)!='reports/release.json']
for p in data:check(p)
media=[p for p in data if p.suffix=='.mp4']
assert all(p.stat().st_size<100*1024*1024 for p in data)
assert len(list(Path('comparison/screenshots').glob('final*.png')))==45
assert len(list(Path('noema/tests').glob('*.mp4')))==78
assert len(Path('reports/captions.csv').read_text().splitlines())==112
assert json.loads(Path('reports/video.json').read_text())['frames']==19800
base=json.loads(Path('benchmarks/baseline/reports/tests.json').read_text())
current=json.loads(Path('reports/tests.json').read_text())
same={x['path']:x['sha256'] for x in base}=={x['path']:x['sha256'] for x in current}
summary=dict(files_checked=len(data),media_files=len(media),payload_bytes=sum(p.stat().st_size for p in data),largest_file=str(max(data,key=lambda p:p.stat().st_size)),stress_files_match_baseline=same,caption_count=111,scan='Names, UTF-8 text, image metadata, MP4 metadata and stream inventory. Static font and numeric data excluded from text scanning.')
Path('reports/release.json').write_text(json.dumps(summary,indent=2))
with open('SHA256SUMS','w') as out:
 for p in files():print(hashlib.sha256(p.read_bytes()).hexdigest(),p,sep='  ',file=out)
print(summary)
