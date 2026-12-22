import numpy as np
from PIL import Image
from pathlib import Path
import json,platform,psutil,subprocess
p=Path('shared/assets')
def cmd(c):return subprocess.check_output(c,shell=True,text=True).strip()
json.dump(dict(hardware=cmd("system_profiler SPHardwareDataType SPDisplaysDataType | grep -E 'Chip|Cores|Memory|Metal'"),os=cmd('sw_vers'),free=psutil.disk_usage('.').free,rust=cmd('rustc -V'),ffmpeg=cmd('ffmpeg -version | head -1'),noema='local workspace 0.1.0 / pedagogy 2.3.0',python=platform.python_version()),open('reports/environment.json','w'),indent=2)
paths=['M100 0 A100 100 0 1 0 -100 0 A100 100 0 1 0 100 0 Z','M100 0 A100 55 0 1 0 -100 0 A100 55 0 1 0 100 0 Z','M0 85 C-145 -12 -58 -106 0 -50 C58 -106 145 -12 0 85 Z','M0 -95 L23 -30 94 -30 37 12 58 83 0 40 -58 83 -37 12 -94 -30 -23 -30 Z','M0 -18 C-110 -152 -148 -20 -64 6 C-132 35 -47 130 0 24 C47 130 132 35 64 6 C148 -20 110 -152 0 -18 Z',
'M 22 156 C 29 107 138 82 228 91 C 278 94 311 89 342 68 Q 349 66 346 75 Q 342 89 330 99 C 422 111 465 157 532 140 C 566 132 580 110 586 83 C 550 78 524 56 514 20 Q 549 38 576 34 C 599 31 610 43 616 52 C 632 24 662 20 701 18 C 678 40 676 83 618 89 C 603 158 548 212 464 221 C 393 229 334 219 284 215 C 325 248 342 276 351 300 C 292 297 232 265 205 224 Q 187 219 184 207 C 114 209 54 197 28 168 Q 107 190 168 157 Q 86 182 22 156 Z']
(p/'paths.txt').write_text('\n'.join(paths))
(p/'whale.svg').write_text('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 720 320"><path fill="none" stroke="#4ECDC4" stroke-width="2" d="'+paths[-1]+'"/></svg>')
for n in [256,512,1024]:
 rng=np.random.default_rng(902); y,x=np.mgrid[:n,:n]/n
 d=np.hypot(x-.64,y-.28)
 a=.07+.45*y+.24*np.exp(-d*7)+.045*np.sin(8*x+5*y)
 for i in range(260):
  u,v=rng.random(2);a+=rng.random()*.8*np.exp(-((x-u)**2+(y-v*.53)**2)/.000002)
 a[d<.095]=.98
 for j in range(4):
  h=.53+.065*j-.22*abs(np.cos(4*x+2*j))+.08*np.sin(9*x+j)
  for k in range(4,10):h+=rng.normal(size=1)*np.sin(2**k*x+j)/2**(k*.78)
  a=np.where(y>h,.37-.103*j+np.maximum(0,np.gradient(h,axis=1)*n)*np.exp(-18*(y-h))*.076,a)
 lake=.09+.15*(1-y)+np.exp(-abs(x-.64+.03*np.sin(y*290))*10)*(.21+.24*np.sin(315*y)+.24*np.cos(893*y))
 a=np.where(y>.69,lake+.033*np.sin(x*66+y*510),a)
 for i in range(55):
  u=rng.random()*.42;v=.66+.22*rng.random();s=rng.random()*.27
  a=np.where((abs(x-u)<(.18+.04*np.cos(270*y))*(y-v+s))&(y<v),.026,a)
 b=.04+.9*(np.cos(38*np.hypot(x-.42,y-.45)+4*np.arctan2(y-.45,x-.42))>0)*np.exp(-4*((x-.42)**2+(y-.45)**2))
 for name,z in [('moon',a),('spiral',b)]:
  img=np.uint8(np.clip(z,0,1)*255);img.tofile(p/f'{name}{n}.raw');Image.fromarray(img).save(p/f'{name}{n}.png')
