import numpy as np,json
from scipy.integrate import quad
from scipy.special import sici
from pathlib import Path
from PIL import Image
pi=np.pi
results={}
def check(key,val,target,tol):
 diff=float(abs(val-target));results[key]=dict(value=float(val),reference=float(target),tolerance=tol,absolute_error=diff,passed=bool(diff<=tol))
x=np.linspace(-20,20,501)
check('Euler max norm',np.max(abs(np.exp(1j*x)-np.cos(x)-1j*np.sin(x))),0,1e-14)
for n in range(1,12):
 b=2/pi*quad(lambda t:np.sin(n*t),0,pi)[0]
 check('square b'+str(n),b,4/pi/n if n%2 else 0,1e-12)
g=sici(pi)[0]/pi-.5
check('Gibbs limiting fraction',g,.089489872236,1e-11)
for n in (5,10,20,50,100,500,1000):
 k=np.arange(1,2*n,2);dx=pi/(2*n);v=4/pi*sum(np.sin(k*dx)/k)
 check('Gibbs peak N='+str(n),v,2/pi*quad(lambda x:np.sin(2*n*x)/np.sin(x),0,dx)[0],1e-11)
 check('peak derivative N='+str(n),4/pi*sum(np.cos(k*dx)),0,1e-9)
z=np.fromfile('noema/src/intro/p5.bin','<c16').conj();a=np.fft.fft(z)/len(z);j=np.argsort(-abs(a[1:]))+1
freq=np.fft.fftfreq(len(z))*len(z);modes={}
for n in [1,3,5,10,25,50,100,250,500,1000]:
 sel=j[:n];v=a[0]+np.exp(2j*pi*np.outer(np.arange(len(z))/len(z),freq[sel]))@a[sel]
 err=np.mean(abs(v-z)**2)**.5;check('whale RMS '+str(n),err,np.linalg.norm(a[j[n:]]),1e-9);modes[n]=float(err)
np.savetxt('shared/whale-modes.csv',np.c_[freq[j],a[j].real,a[j].imag,abs(a[j]),np.angle(a[j])],delimiter=',',header='signed_frequency,real,imaginary,radius,phase_cartesian_radians')
t=np.arange(4096)/4096
for n in [-9,9]:
 check('signed mode '+str(n),np.fft.fftfreq(len(t))[np.argmax(abs(np.fft.fft(np.exp(2j*pi*n*t))))]*len(t),n,1e-10)
f=np.sin(4*pi*t)+.6*np.sin(10*pi*t)+.3*np.cos(18*pi*t)
for k,c in zip([2,5,9],[-.5j,-.3j,.15]):
 coef=np.fft.fft(f)[k]/len(t);check('amplitude '+str(k),2*abs(coef),2*abs(c),1e-12);check('phase residual '+str(k),abs(coef-c),0,1e-12)
def H(x):return np.clip(x+.5,0,.5)**2+np.clip(x,0,1)-.5*np.clip(x,0,1)**2
check('box tent max error',max(abs(quad(lambda x:max(0,min(1+2*(u-x),1-u+x)),-1,1,points=[u+.5,u,u-1])[0]-H(u+1)+H(u-1)) for u in np.linspace(-2,2,91)),0,1e-12)
I=np.asarray(Image.open('shared/image0.png'))/255
F=np.fft.fft2(I);check('2D round trip',np.max(abs(np.fft.ifft2(F)-I)),0,1e-12)
check('conjugate residual',np.max(abs(F-np.roll(F[::-1,::-1],(1,1),(0,1)).conj())),0,1e-8)
x=np.linspace(0,1,129);w=pi*np.arange(1,29)
def plate(t):
 def kernel(p,s):
  return np.sin(np.outer(x,w))@(2*np.sqrt(2*pi)*s*np.sin(p*w)*np.exp(-w*w*(.5*s*s+.032*t)))
 return sum(a*np.outer(kernel(y0,s),kernel(x0,s)) for x0,y0,a,s in [(.31,.31,1,.082),(.73,.42,.91,.11),(.42,.72,.81,.107)])
u=np.array([plate(t) for t in np.linspace(0,4.158,65)])
check('boundary',np.max(abs(u[:,[0,-1],:]))+np.max(abs(u[:,:,[0,-1]])),0,1e-12)
check('L2 energy growth',max(0,np.diff((u*u).sum((1,2))).max()),0,1e-10)
check('peak growth',max(0,np.diff(u.max((1,2))).max()),0,1e-10)
check('rod boundary',max(abs(np.sin(pi*np.array([1,3,5,7])))),0,1e-12)
check('mode 3 to 1 log decay',np.log(np.exp(-.032*(3*pi)**2))/np.log(np.exp(-.032*pi*pi)),9,1e-11)
v=plate(.12);lap=(v[2:,1:-1]+v[:-2,1:-1]+v[1:-1,2:]+v[1:-1,:-2]-4*v[1:-1,1:-1])*128**2
check('PDE finite difference relative residual',np.linalg.norm(((plate(.12001)-plate(.11999))/.00002)[1:-1,1:-1]-.032*lap)/np.linalg.norm(.032*lap),0,.003)
Path('reports/math.json').write_text(json.dumps(results,indent=2));print(len(results),[k for k,v in results.items() if not v['passed']],modes)
