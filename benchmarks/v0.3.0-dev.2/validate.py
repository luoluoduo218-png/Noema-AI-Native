import numpy as np, json
from scipy.integrate import quad
from scipy.special import sici
from collections import defaultdict
from pathlib import Path
groups=defaultdict(list)
for line in open('reports/probes.txt'):
 key,*v=line.split();groups[key].append(list(map(float,v)))
results={}
def check(k,x,tol=1e-9):
 e=float(np.max(np.abs(x)))
 results[k]=dict(max_absolute_error=e,tolerance=tol,passed=e<=tol)
pi=np.pi
x,a,b=np.array(groups['turn']).T;check('Euler coordinates',a+1j*b-np.exp(1j*x))
check('square sine coefficients',[quad(lambda x:np.sin(k*x),0,pi)[0]*2/pi-(4/(k*pi) if k%2 else 0) for k in range(1,21)])
for n,x,y in groups['peak']:
 k=np.arange(1,2*n,2)
 check(f'peak {n}',[y-4/pi*np.sum(np.sin(k*x)/k),np.mean(np.cos(k*x))])
check('Gibbs fraction', (y-1)/2-(sici(pi)[0]/pi-.5),1e-7)
check('one-second complex means',[a+1j*b-v for (_,a,b),v in zip(groups['tone'],[-.5j,-.3j,.15])])
check('convolution',[y-quad(lambda x:max(0,min(1+2*(t-x),1-t+x)),-1,1,points=[t+.5,t,t-1])[0] for t,y in groups['area']])
a=np.loadtxt('outline.txt');l=np.r_[0,np.cumsum(np.linalg.norm(np.diff(a,axis=0),axis=1))]
z=np.interp(np.arange(8192)*l[-1]/8192,l,a[:,0]+1j*a[:,1])
_,x,y=np.array(groups['sample']).T;check('arc length',z-x-1j*y)
h=np.fft.fft(z)/8192;freq=np.fft.fftfreq(8192)*8192;ix=np.r_[0,1+np.argsort(-abs(h[1:]))]
for n,x,y,e in groups['whale']:
 j=ix[:int(n)+1];g=h.copy();g[j]=0
 check(f'signed chain and RMS {n}',[np.sum(h[j]*np.exp(2j*pi*.326*freq[j]))-x-1j*y,np.linalg.norm(g)-e])
a=np.fromfile('moon512.bin').reshape(512,512);h=np.fft.fft2(a);k=np.fft.fftfreq(512)*512
for r,e,y,imag in groups['image']:
 b=np.fft.ifft2(h*(np.hypot(k,k[:,None])<=r))
 check(f'frequency disk {r}',[np.sqrt(np.mean((b.real-a)**2))-e,b.flat[3000]-y,imag])
x=np.linspace(0,pi,128);u=sum(b*np.outer(np.sin(k*x),np.sin(m*x)) for m,k,b in [(1,1,.74),(3,1,.34),(1,3,-.13),(3,3,-.07),(2,2,.13)])
from scipy.fft import dstn,idstn
h=dstn(u[1:-1,1:-1],type=1);k=np.arange(1,127)**2;prev=np.inf
for t,hi,lo,edge,e,v in groups['plate']:
 a=idstn(h*np.exp(-pi*pi*.01*t*(k+k[:,None])),type=1)
 check(f'plate DST and stability {t}',[hi-a.max(),lo-min(a.min(),0),edge,e-np.sum(a*a),v-a[38,52],max(0,e-prev)])
 prev=e
Path('reports/math.json').write_text(json.dumps(results,indent=2))
print(len(results),'checks',[(k,v) for k,v in results.items() if not v['passed']]);assert all(v['passed'] for v in results.values())
