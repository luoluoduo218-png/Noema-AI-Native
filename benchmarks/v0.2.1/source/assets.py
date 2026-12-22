import numpy as np, pathlib, re
p=pathlib.Path("data")
whale="M -440 -12 C -439 -101 -350 -133 -249 -125 C -156 -119 -49 -81 42 -83 C 76 -84 102 -111 119 -106 C 119 -93 107 -80 106 -74 C 200 -46 282 -41 339 -122 C 314 -147 273 -147 256 -219 C 323 -200 357 -210 378 -156 C 405 -216 469 -216 500 -215 C 484 -172 444 -148 401 -128 C 363 -16 320 32 228 59 C 108 93 48 108 -49 111 C -80 142 -152 208 -244 215 C -221 183 -164 145 -156 107 C -300 101 -405 75 -437 15 C -361 40 -293 31 -255 15 C -324 29 -389 21 -440 -12 Z"
(p/'whale.svg').write_text('<svg xmlns="http://www.w3.org/2000/svg" viewBox="-520 -260 1060 530"><path d="'+whale+'" fill="none" stroke="#58A6FF" stroke-width="3"/></svg>')
a=np.array(list(map(float,re.findall(r'-?\d+',whale)))).reshape(-1,2)
t=np.arange(256)[:,None]/256
pts=[(1-t)**3*x+3*t*(1-t)**2*y+3*t*t*(1-t)*z+t**3*w for x,y,z,w in [a[i:i+4] for i in range(0,len(a)-1,3)]]
a=np.vstack(pts+[a[:1]])*[1,-1]
np.savetxt(p/'outline.txt',a)
for n in [256,512,1024]:
 y,x=np.mgrid[0:n,0:n]/n
 rng=np.random.default_rng(37)
 rad=np.hypot(x-.68,y-.26)
 v=.045+.33*y+.52*np.exp(-rad*10)+.44*(rad<.094)
 v+= (rng.random((n,n))>.9991)*rng.random((n,n))
 for i in range(4):
  edge=.4+.08*i+.084*np.sin(10*x+i*2)+.05*np.cos(17*x+i)+sum(.035/k*np.sin(x*41*k+i*k*k) for k in range(1,21))
  v=np.where(y>edge,.32-i*.082+.06*np.sin(12*x+i),v)
 v=np.where(y>.7,.07+.54*np.exp(-10*abs(x-.68))*(.6+.4*np.sin(521*y+np.sin(x*39)*4)),v)
 u=np.clip(.15+.76*(np.hypot(x-.45,y-.52)<.32)-.78*(np.hypot(x-.55,y-.45)<.30)+.08*np.cos(40*y),0,1)
 for im,name in [(v,"lake"),(u,"crescent")]:
  (p/f'{name}{n}.pgm').write_bytes(f'P5\n{n} {n}\n255\n'.encode()+np.uint8(im.clip(0,1)*255).tobytes())
