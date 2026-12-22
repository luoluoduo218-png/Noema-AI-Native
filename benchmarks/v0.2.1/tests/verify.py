import numpy as np,json,csv
from pathlib import Path
values={}
for row in csv.DictReader(open('data/probes.csv')):
 values.setdefault(row['measure'],[]).append((float(row['x']),float(row['value'])))
out={}
def check(k,f,tol=1e-10):
 x,v=np.array(values[k]).T
 e=float(abs(v-f(x)).max())
 out[k]=dict(max_abs_error=e,tolerance=tol,passed=e<=tol,observations=len(x))
check('real',lambda x:np.exp(1j*x).real)
check('imag',lambda x:np.exp(1j*x).imag)
pi=np.pi
check('wave',lambda x:sum(4*np.sin(j*x)/(j*pi) for j in range(1,10,2)))
def peak(n):
 j=np.arange(1,2*n,2)
 return np.sum(4*np.sin(pi*j/(2*n))/(j*pi))
check('peak',np.vectorize(peak))
out['jump_fraction']=(peak(1000)-1)/2
a=np.loadtxt('data/outline.txt')
s=np.r_[0,np.cumsum(np.linalg.norm(np.diff(a,axis=0),axis=1))]
z=np.interp(np.arange(8192)*s[-1]/8192,s,(a[:,0]+1j*a[:,1])/500)
c=np.fft.fft(z)/8192
freq=np.fft.fftfreq(8192)*8192
order=np.r_[0,1+np.argsort(-abs(c[1:]))]
def whirl(n):
 k=order[:int(n)+1]
 ref=np.zeros_like(c);ref[k]=c[k]
 return np.sqrt(np.mean(abs(z-np.fft.ifft(8192*ref))**2)),np.sum(c[k]*np.exp(2j*pi*freq[k]*.314))
check('whale_rms',lambda x:np.array([whirl(n)[0] for n in x]))
check('tip_x',lambda x:np.array([whirl(n)[1].real for n in x]))
check('tip_y',lambda x:np.array([whirl(n)[1].imag for n in x]))
out['whale_rms_curve']=values['whale_rms']
check('spectrum_re',lambda x:.15*(x==9))
check('spectrum_im',lambda x:-.5*(x==2)-.3*(x==5))
def primitive(x):
 return np.select([x<0,x<.5,x<2],[0,x**2,1-(2-x)**2/3],default=1.)
check('area',lambda x:primitive(x+1)-primitive(x-1),5e-6)
check('edge',lambda t:0)
check('decay',lambda t:np.exp(-.4*pi*pi*t))
check('heat',lambda t:sum(b*np.exp(-.04*pi*pi*(i*i+j*j)*t)*np.sin(i*pi/4)*np.sin(j*pi/4) for i,j,b in [(1,1,.79),(3,1,.32),(1,3,.28),(3,3,.105),(2,2,.095)]))
a=np.frombuffer(Path('data/lake512.pgm').read_bytes()[-512**2:],dtype='uint8')/255
check('inverse',lambda x:a)
out['mode_factors_bounded']=all(0<=v<=1 for t,v in values['decay'])
out['pass']=all(d['passed'] for d in out.values() if isinstance(d,dict)) and out['mode_factors_bounded'] and abs(out['jump_fraction']-.08949)<1e-6
Path('tests/validation.json').write_text(json.dumps(out,indent=2,default=lambda x:x.item()))
print(out['pass'],[(k,v) for k,v in out.items() if isinstance(v,dict) and not v['passed']])
