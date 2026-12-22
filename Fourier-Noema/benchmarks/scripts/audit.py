import json,csv, numpy as np
from pathlib import Path
from run import lens
p=Path('reports')
v=np.loadtxt('benchmarks/results/motion.csv',delimiter=',')
r=json.load(open(p/'video.json'))
values=[]
for i,n in enumerate(lens):
 a=sum(lens[:i])*30;b=a+n*30
 w=v[(v[:,0]>a)&(v[:,0]<b)]
 values.append([i+1,len(w),*(float(np.mean(w[:,2]>t)) for t in [.0001,.0005,.001,.002])])
with open(p/'motion.csv','w') as f:
 out=csv.writer(f);out.writerow(['chapter','frame_pairs','0.01%','0.05%','0.1%','0.2%']);out.writerows(values);out.writerow(['all',len(v)]+[float(np.mean(v[:,2]>t))for t in [.0001,.0005,.001,.002]])
print({k:r[k] for k in ['size','frames','duplicate','black','pts_error']})
print((p/'motion.csv').read_text().splitlines()[-1])
a=list(csv.DictReader(open(p/'chapters.csv')))
f=np.vstack([np.loadtxt(x['source']+'.frames',skiprows=1,delimiter=',') for x in a])
s=sum(float(x['elapsed']) for x in a)
print('fps',len(f)/s,'wall ms',s*1000/len(f),'work percentiles ms',np.percentile((f[:,2]+f[:,3])*1000,[50,95,99]),'sums',f[:,1:5].sum(axis=0))
print('tests',len(json.load(open(p/'tests.json'))))
