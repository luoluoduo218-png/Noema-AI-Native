from pathlib import Path
import subprocess,json
subprocess.run(['ffmpeg','-v','error','-xerror','-i','output/Fourier.mp4','-map','0:v:0','-fps_mode','passthrough','-f','framecrc','-y','review/framehash.txt'],check=True)
rows=[s.split(',') for s in Path('review/framehash.txt').read_text().splitlines() if not s.startswith('#')]
dups=[i for i in range(1,len(rows)) if rows[i][-1]==rows[i-1][-1]]
result=dict(frames=len(rows),pts_contiguous=all(int(r[2])==i for i,r in enumerate(rows)),adjacent_identical_count=len(dups),adjacent_identical_indices=dups)
Path('review/frames.json').write_text(json.dumps(result,indent=2))
print(str(result)[:250])
