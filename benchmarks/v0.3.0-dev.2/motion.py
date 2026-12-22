import subprocess as sp,numpy as np,json
from pathlib import Path
cmd=['./ffmpeg','-loglevel','error','-i','output/Fourier-Analysis.mp4','-vf','crop=1920:720:0:234,scale=480:180,format=gray','-pix_fmt','gray','-f','rawvideo','-']
proc=sp.Popen(cmd,stdout=sp.PIPE)
rows=[]
for sec in range(660):
 a=np.frombuffer(proc.stdout.read(480*180*30),np.uint8).reshape(30,180,480)
 change=np.ptp(a,axis=0)
 rows.append([sec,int((change>=24).sum()),int((change>=48).sum())])
assert proc.wait()==0
np.savetxt('reports/motion.csv',rows,fmt='%d',delimiter=',',header='second,pixels_range_ge_24,pixels_range_ge_48')
print([(v,int(np.sum(np.array(rows)[:,2]>=v))) for v in (10,50,100,200)])
