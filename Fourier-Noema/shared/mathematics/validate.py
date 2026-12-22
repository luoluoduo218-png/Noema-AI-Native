from pathlib import Path
import numpy as np,json
from scipy.special import sici
from scipy.integrate import quad
from scipy.fft import dstn,idstn
d=Path('shared/reference-data')
o=json.load(open(d/'rust.json'))
r={}
def check(name,x,tol):
 v=float(np.max(np.abs(x)));r[name]=dict(error=v,tolerance=tol,passed=v<tol)
c=lambda v: np.array(v)@np.array([1,1j])
check('Euler',c(o['euler'])-np.exp(.3j*np.arange(40)),1e-14)
for n,y,rms in o['gibbs']:
 k=np.arange(1,2*n,2)
 check('peak'+str(n),4/np.pi*sum(np.sin(k*np.pi/(2*n))/k)-y,2e-12)
 check('RMS'+str(n),np.sqrt(1-8/np.pi**2*sum(1./k**2))-rms,2e-12)
check('odd and even coefficients',[quad(lambda x: np.sign(np.sin(x))*np.sin(j*x),0,2*np.pi,points=[np.pi])[0]/np.pi-(4/np.pi/j if j%2 else 0) for j in range(1,13)],1e-12)
limit=sici(np.pi)[0]/np.pi-.5
finite=(o['gibbs'][-1][1]-1)/2
half=(o['gibbs'][-2][1]-1)/2
check('Gibbs extrapolated',limit-(4*finite-half)/3,1e-12)
check('Gibbs finite N correction',finite-limit-1/(24*1000**2),1e-12)
z=np.fromfile(d/'path.f64','<c16')
f=np.fft.fft(z)/len(z)
k,re,im=np.array(o['coeff']).T;k=k.astype(int)
check('signed DFT',f[k]-re-1j*im,1e-12)
signs=[int(sum(k<0)),int(sum(k>0))];g=np.zeros_like(f);g[k]=f[k];g[0]=f[0]
check('path RMS',np.linalg.norm(z-np.fft.ifft(g)*len(z))/np.sqrt(len(z))-o['rms'],1e-12)
t=np.arange(4096)/4096
a=np.sin(4*np.pi*t)+.6*np.sin(10*np.pi*t)+.3*np.cos(18*np.pi*t)
check('FFT normalization',2*abs(np.fft.rfft(a)[[2,5,9]]/len(t))-[1,.6,.3],1e-13)
check('winding',c(o['wind'])-[-.5j,-.3j,.15],1e-12)
check('convolution',[quad(lambda u:max(0,1-abs(t-u-.68)/1.08),-1.25,1.25,points=[t-.68+s for s in [-1.08,0,1.08]])[0]-a for t,a in zip(np.arange(71)/10-3,o['convolution'])],1e-10)
img=np.fromfile('shared/assets/moon512.raw',np.uint8).reshape(512,512)/255
a=np.fft.fft2(img);check('inverse FFT2',np.fft.ifft2(a)-img,1e-13);check('Noema inverse FFT2',o['fft_err'],1e-11)
check('conjugate symmetry',a-np.conj(a[np.ix_(-np.arange(512),-np.arange(512))]),1e-9)
x=np.arange(1,127)/127
k=np.arange(1,19)
def mode(c):return (.417*np.sin(np.pi*k*c)*np.exp(-.0035*(np.pi*k)**2))@np.sin(np.pi*k[:,None]*x)
u=sum(w*np.outer(mode(y),mode(x)) for x,y,w in [(.28,.34,1),(.72,.35,.81),(.56,.70,.94)])
d0=dstn(u,type=1,norm='ortho');freq=np.arange(1,127)**2
for t,m,h,e,b in o['heat']:
 v=idstn(d0*np.exp(-.14*np.pi**2*(freq+freq[:,None])*t),type=1,norm='ortho')
 check('heat '+str(t),[v.max()-m,v[63,63]-h,(v**2).sum()-e,b],1e-9)
check('energy growth',np.maximum(0,np.diff(np.array(o['heat'])[:,3])),1e-14)
check('rod endpoints',[sum(a*np.sin(np.pi*n)*np.exp(-.14*(np.pi*n)**2*t) for n,a in [(1,.62),(3,-.16),(5,.105),(9,.067),(15,.034)]) for t in [0,.01,.1,1]],1e-14)
json.dump(dict(results=r,gibbs_limit=limit,whale_rms=o['rms'],frequency_signs=signs,heat=o['heat']),open('reports/validation.json','w'),indent=2)
print(len(r),[(k,v) for k,v in r.items() if not v['passed']])
assert all(a['passed'] for a in r.values())
