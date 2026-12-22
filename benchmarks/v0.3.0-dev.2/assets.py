import numpy as np
from pathlib import Path
# Hand-authored cubic control points, starting at the upper jaw.
path="""M 44 294
C 65 225 195 138 338 150
C 407 149 464 174 531 179
C 554 166 559 136 587 138
C 585 158 605 183 642 188
C 734 203 840 171 877 113
C 849 109 813 99 790 51
C 833 59 876 40 900 82
C 918 33 970 42 1018 9
C 999 74 968 108 913 116
C 879 225 746 323 584 359
C 522 373 483 384 445 389
C 477 421 547 455 575 507
C 496 500 392 454 349 396
C 219 404 116 378 62 328
C 121 356 212 338 256 305
C 202 332 97 347 48 313
C 40 307 40 301 44 294"""
Path('whale.svg').write_text('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1050 530"><path d="'+path+' Z" fill="none" stroke="#4ECDC4" stroke-width="3"/></svg>')
a=np.array([44,294]);points=[a]
for row in path.splitlines()[1:]:
 b,c,d=np.array(row.split()[1:],float).reshape(3,2)
 for t in np.arange(1,129)/128:points.append((1-t)**3*a+3*t*(1-t)**2*b+3*t*t*(1-t)*c+t**3*d)
 a=d
np.savetxt('outline.txt',(np.array(points)-[530,260])*[1,-1])
def moon(n):
 y,x=np.mgrid[:n,:n]/n
 rng=np.random.default_rng(24)
 z=.06+.32*y+.25*np.exp(-25*((x-.65)**2+(y-.31)**2))
 z+=.04*(.5+np.sin(45*y+6*x))*np.exp(-120*(y-.37)**2)
 z+=.68*(rng.random((n,n))<.0016)*(y<.42)
 z=np.where((x-.65)**2+(y-.31)**2<.012,1.,z)
 for i in range(4):
  h=.42+.066*i+.085*np.sin(7*x+2*i)+.043*np.sin(22*x+i)+.016*np.sin(67*x+7*i)+.006*np.sin(182*x)
  z=np.where(y>h,.39-.099*i+.07*np.exp(-30*(y-h)),z)
 lake=.125+.09*np.cos(25*x+10*y)+.63*np.exp(-90*(x-.65+.035*np.sin(342*y))**2)*(.55+.45*np.cos(403*y+12*x))
 z=np.where(y>.728+.005*np.sin(77*x),lake,z)
 z=np.where(y>.92+.08*np.cos(5*x)+.012*np.sin(40*x),.025,z)
 z.clip(0,1).astype('<f8').tofile(f'moon{n}.bin')
for n in [256,512,1024]:moon(n)
