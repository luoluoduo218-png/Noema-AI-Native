from run import *
cases=[(b,n) for b,ns in enumerate([[100,500,1000,2000,5000],[1000,10000,50000,100000],[32,64,128,256,512],[1000,10000,50000,100000],[1],[256,512,1024],[10,50,100,200]]) for n in ns]
for r in range(3):
 for b,n in cases[9*r:]+cases[:9*r]:
  id=chr(97+b)+str(n);tag=id+'-'+str(r)
  if P('benchmarks/logs/'+tag).exists():continue
  m=dict(width=1920,fps=60,require_evidence=True,chapters=[dict(id=id,custom='intro',seconds=5,params=dict(b=b,n=n),scratch_mib=round(6+(n*n*0.00009 if b in (2,5) else n*0.00005)),checks=[[0,'n',n,0.001]])])
  P('stress/film.json').write_text(json.dumps(m))
  if run('draft-'+tag,['noema','native','stress','draft','-o','stress.png'],180):break
  run(tag,['noema','native','stress','finish','--trace'],180)
 else:continue
 break
