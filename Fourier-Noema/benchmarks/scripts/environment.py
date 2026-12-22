import json,platform,psutil,subprocess
from pathlib import Path
def run(cmd):
 return subprocess.check_output(cmd,shell=True,text=True).strip()
info=dict(os=platform.platform(),cores=psutil.cpu_count(),memory_bytes=psutil.virtual_memory().total,free_bytes=psutil.disk_usage('.').free,rust=run('rustc -V'),ffmpeg=run('ffmpeg -version | head -1'),python=platform.python_version(),engine='Noema workspace 0.1.0, bundled Rust libraries',renderer='CpuRenderer',fps=30,benchmark_fps=60,width=1920,height=1080)
if platform.system()=='Darwin':
 info['hardware']=run("system_profiler SPHardwareDataType SPDisplaysDataType | grep -E 'Chip|Cores|Memory|Metal'")
Path('reports/environment.json').write_text(json.dumps(info,indent=2))
