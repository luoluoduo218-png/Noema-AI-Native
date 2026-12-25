from run import *
import shutil
def project(name):
 if not P(name).exists():sp.run(['noema','native',name,'init'],check=True)
 shutil.copy('noema/src/main.rs',name+'/src/main.rs')
def export(name,tag):
 if run('draft-'+tag,['noema','native',name,'draft','-o',tag+'.png'],180):raise RuntimeError(tag)
 if run(tag,['noema','native',name,'finish','--trace'],180):raise RuntimeError(tag)
 return json.loads(P('benchmarks/logs/'+tag).read_text().splitlines()[-1])
project('symbols')
src=(P('common.rs').read_text()+P('bench.rs').read_text()).replace('x_k','x_(k)').replace('y_k','y_(k)')
src=src[:src.index('        4 => {')]+'''        4 => {
 for i in 0..4{
 let h=f.q*1.26-i as f64*0.08;
 let q=smooth(h*3.3)*(1.-smooth((h-0.69)*3.3));
 let u=smooth((h-0.32)*3.2);
 let y=135.+i as f64*199.;
 let x=545.-175.*q;
 let y2=y+37.*(PI*q).sin();
 txt(&mut s,"sum",x-156.,y,1.,W);
 txt(&mut s,"open",x-80.,y,1.,a(W,1.-q));
 for (id,opacity) in [("x",1.-u),("x2",u)]{txt(&mut s,id,x,y,1.,a(G,opacity))}
 txt(&mut s,"plus",x+130.+95.*q,y,1.,W);
 txt(&mut s,"sum",x+260.+130.*q,y2,1.,a(W,q));
 txt(&mut s,"y",x+252.+305.*q,y2,1.,Y);
 txt(&mut s,"close",x+335.+305.*q,y2,1.,a(W,1.-q));
 txt(&mut s,"eq",1060.,y,1.,W);
 txt(&mut s,"sum",1160.,y,1.,V);
 txt(&mut s,"open",1230.,y,1.,W);
 for (id,opacity) in [("x",1.-u),("x2",u)]{txt(&mut s,id,1300.,y,1.,a(G,opacity))}
 txt(&mut s,"plus",1375.,y,1.,W);
 txt(&mut s,"y",1450.,y,1.,Y);
 txt(&mut s,"close",1515.,y,1.,W);
 }
 for (id,u)in[("m",1.-smooth((f.q-0.3)*3.)),("mt",smooth((f.q-0.3)*3.))]{txt(&mut s,id,102.,395.+100.*t.sin(),0.9,a(V,u))}
 }
'''+src[src.index('        5 => {'):]
P('symbols/src/intro.rs').write_text(src)
P('symbols/film.json').write_text(json.dumps(dict(width=1920,fps=60,require_evidence=True,chapters=[dict(id='e2',custom='intro',seconds=5,params=dict(b=4,n=1),scratch_mib=6,checks=[[0,'n',1,.001]])])))
for i in range(3):
 if not P(f'benchmarks/logs/e2-{i}').exists():export('symbols',f'e2-{i}')
project('highlights')
shutil.copytree('noema/src/intro','highlights/src/intro',dirs_exist_ok=True)
P('highlights/src/intro.rs').write_text(P('noema/src/intro.rs').read_text().replace('let t = f.time;', 'let t = f.time+f.param("offset")?;'))
m=json.load(open('noema/film.json'));chap=[]
for k,offset,seconds,goal in [(2,34,16,100),(3,78,42,500),(4,43,26,None),(6,44,41,2+361*(13/15)**2),(7,57,42,None)]:
 c=m['chapters'][k];c.update(seconds=seconds,focus=[1,seconds/2,seconds-1]);c['params']['offset']=offset
 if k==4:c['checks']=[[10,'proof',.5,1e-6],[17,'proof',.3,1e-6],[23,'proof',.15,1e-6]]
 elif k==7:
  import numpy as np
  time=.005+4.1*(5/58)**4;w=np.pi*np.arange(1,29)
  def kernel(p,s):return np.sin(np.outer(np.linspace(0,1,129),w))@(2*np.sqrt(2*np.pi)*s*np.sin(w*p)*np.exp(-w*w*(.5*s*s+.032*time)))
  goal=sum(a*np.outer(kernel(y,s),kernel(x,s)) for x,y,a,s in [(.31,.31,1,.082),(.73,.42,.91,.11),(.42,.72,.81,.107)]).max()
  c['checks']=[[0,'proof',float(goal),1e-6]]
 else:c['checks']=[[0,'proof',goal,1e-6]]
 chap.append(c)
m['chapters']=chap
P('highlights/film.json').write_text(json.dumps(m,indent=2))
receipt=export('highlights','highlights')
if not P('Highlights.mp4').exists():os.link(receipt['video'],'Highlights.mp4')
