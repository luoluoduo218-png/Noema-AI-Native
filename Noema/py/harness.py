"""Phase 0 instruments. Results distinguish measured values, missing inputs and fixtures."""
import argparse
import csv
import hashlib
import json
import math
import os
import platform
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]

def version(command):
    try:
        p=subprocess.run(command,capture_output=True,text=True,timeout=10)
        return p.stdout.strip() if p.returncode==0 else None
    except (FileNotFoundError, subprocess.TimeoutExpired):
        return None

def hardware():
    files=[ROOT/"Cargo.lock",*sorted((ROOT/"crates").rglob("*.rs")), *sorted((ROOT/"py").glob("*.py")),ROOT/"fonts/manifest.toml"]
    digest=hashlib.sha256()
    for p in files:
        digest.update(p.relative_to(ROOT).as_posix().encode()+b"\0"+p.read_bytes())
    gpu=version(["system_profiler","SPDisplaysDataType"]) if sys.platform=="darwin" else version(["nvidia-smi","--query-gpu=name","--format=csv,noheader"])
    return {"platform":platform.platform(),"machine":platform.machine(),"cpu":version(["sysctl","-n","machdep.cpu.brand_string"]) or platform.processor(),"gpu":gpu,"rustc":version([shutil.which("rustc") or str(Path.home()/".cargo/bin/rustc"),"-V"]),"commit":version(["git","-C",str(ROOT),"rev-parse","HEAD"]),"source_sha256":digest.hexdigest()}

def save(p,data):
    p.parent.mkdir(parents=True,exist_ok=True);p.write_text(json.dumps(data,indent=2,ensure_ascii=False,allow_nan=False)+"\n",encoding="utf-8")

def baseline(args):
    from corpus import TOPICS
    files=sorted(args.corpus.glob("*.noema"))
    if args.limit:
        if args.limit<1:
            raise ValueError("--limit must be positive")
        count=min(args.limit,len(files))
        files=[files[i*len(files)//count] for i in range(count)]
    if not files:raise ValueError("empty corpus")
    args.output.mkdir(parents=True,exist_ok=True)
    rows=[]
    for idx,p in enumerate(files):
        row={"case":p.stem,"noema":{}}
        ir=args.output/(p.stem+".ir.json")
        for key,cmd in [("compile",[args.bin,"compile",str(p),"-o",str(ir)]),("check",[args.bin,"check",str(ir)]),("export",[args.bin,"export",str(ir),"--width",str(args.width),"--fps",str(args.fps),"-o",str(args.output/(p.stem+".mp4"))])]:
            start=time.perf_counter();proc=subprocess.run(cmd,capture_output=True,text=True)
            result={"elapsed_s":time.perf_counter()-start,"exit_code":proc.returncode}
            if key=="check" and proc.stdout:result["violations"]=len(json.loads(proc.stdout)["hard_errors"])
            if proc.stderr:result["stderr"]=proc.stderr[-1200:]
            row["noema"][key]=result
            if proc.returncode and key!="check":break
        if args.manim and ir.exists():
            case,n=p.stem.split("_");dur=json.loads(ir.read_text())["duration"]
            if not args.scripts: raise ValueError("Pass --scripts with your own Manim scenes.")
            script=args.scripts/(p.stem+".py")
            env=dict(os.environ,NOEMA_TOPIC=str(TOPICS.index(case)),NOEMA_CASE=n,NOEMA_DURATION=str(dur))
            cmd=[args.manim,"-qm","--disable_caching","--fps",str(args.fps),"-r",f"{args.width},{round(args.width*9/32)*2}","--media_dir",str(args.output/"manim"/p.stem),str(script),"Lesson"]
            start=time.perf_counter();proc=subprocess.run(cmd,env=env,capture_output=True,text=True)
            row["manim"]={"script":str(script),"elapsed_s":time.perf_counter()-start,"exit_code":proc.returncode,"stderr":proc.stderr[-1200:] if proc.returncode else None}
        rows.append(row)
    data={"host":hardware(),"cases":rows,"manim_authorship":"external" if args.scripts else None,"token_counts":None,"human_ratings":None}
    if args.ratings:
        from scipy.stats import wilcoxon
        with args.ratings.open() as f:r=list(csv.DictReader(f))
        a=[float(i["noema"]) for i in r];b=[float(i["manim"]) for i in r]
        if not a or any(not 1<=v<=5 for v in a+b):raise ValueError("expected paired ratings in 1..5")
        data["human_ratings"]={"n":len(r),"noema_mean":sum(a)/len(a),"manim_mean":sum(b)/len(b),"paired_wilcoxon_p":1.0 if a==b else float(wilcoxon(a,b).pvalue)}
    save(args.output/"baseline.json",data)

def make_spatial(args):
    from PIL import Image,ImageDraw,ImageFont
    import random
    rng=random.Random(42371)
    args.output.mkdir(parents=True,exist_ok=True)
    records=[]
    for i in range(100):
        w,h=480,320;kind=("overlap","overflow","imbalance")[i%3]
        row,col=(rng.randrange(4),rng.randrange(4))
        if kind=="overflow":col=3
        if kind=="imbalance":col=0
        target=f"v{rng.randrange(4)}";x=col*120+60;y=row*80+40
        chosen=int(target[1:])
        pts={};cells=[(a,b) for a in range(4) for b in range(4) if (a,b)!=(col,row)]
        rng.shuffle(cells)
        for k in range(4):
            cx,cy=cells[k];pts[f"v{k}"]=(cx*120+30,cy*80+30)
        pts[target]=(x,y)
        if kind=="overflow":pts[target]=(454,y)
        if kind=="imbalance":pts[target]=(30,y)
        region=f"{'ABCD'[row]}{col+1}"
        for proto in ("scaffold","som","zones"):
            dpath=args.output/proto;dpath.mkdir(exist_ok=True)
            im=Image.new("RGB",(w,h),"#101a24");d=ImageDraw.Draw(im)
            if proto in ("scaffold","zones"):
                for k in range(1,4):
                    d.line((k*120,0,k*120,h),fill="#415569");d.line((0,k*80,w,k*80),fill="#415569")
                for r in range(4):
                    for c in range(4):
                        label=f"{'ABCD'[r]}{c+1}" if proto=="zones" else f"({c*120},{r*80})"
                        d.text((c*120+3,r*80+2),label,fill="#839aaa")
            for name,(xx,yy) in pts.items():
                d.rounded_rectangle((xx,yy-9,xx+44,yy+9),4,fill="#a0dbc9")
                d.text((xx+4,yy-8),name,fill="#101a24")
                if proto!="scaffold":d.text((xx-1,yy-25),"#"+name,fill="#ffdc8a")
            xx,yy=pts[target]
            if kind=="overlap":d.line((xx-20,yy+8,xx+64,yy-8),fill="#f0867b",width=5)
            if kind=="imbalance":d.rectangle((0,max(0,yy-13),xx-3,min(h,yy+13)),fill="#d58e85")
            im.save(dpath/f"{i:03}.png")
        records.append({"case":i,"target":target,"defect":kind,"region":region})
    save(args.output/"truth.json",records)
    save(args.output/"protocols.json",{"task":"Return one JSON object with target (v0..v3), defect (overlap/overflow/imbalance) and region (row A..D, column 1..4).","protocols":["scaffold","som","zones"],"predictions_jsonl":["case","protocol","target","defect","region","tokens"]})
    if args.predictions:
        preds=[json.loads(l) for l in args.predictions.read_text().splitlines() if l.strip()];out={}
        for proto in ("scaffold","som","zones"):
            byid={p["case"]:p for p in preds if p.get("protocol")==proto}
            if len(byid)!=sum(p.get("protocol")==proto for p in preds):raise ValueError("duplicate predictions")
            ok=exact=hallucinations=0;cost=[]
            for truth in records:
                p=byid.get(truth["case"],{});valid=all(isinstance(p.get(k),str) for k in ("target","defect","region"));ok+=valid
                exact+=all(p.get(k)==truth[k] for k in ("target","defect","region"))
                hallucinations+=valid and p["target"] not in ("v0","v1","v2","v3")
                if "tokens" in p:cost.append(int(p["tokens"]))
            out[proto]={"n":100,"parsed":ok,"localized":exact,"unknown_entities":hallucinations,"mean_tokens":sum(cost)/len(cost) if cost else None}
        save(args.output/"ablation.json",{"host":hardware(),"protocols":out})

def compare_frames(reference,candidate):
    import numpy as np
    from PIL import Image
    from scipy.ndimage import binary_dilation,binary_erosion,distance_transform_edt,gaussian_filter
    pairs=sorted(reference.glob("*.png"))
    if not pairs:raise ValueError("no reference frames")
    if {p.name for p in pairs}!={p.name for p in candidate.glob("*.png")}:raise ValueError("frame sets differ")
    rows=[]
    for p in pairs:
        a=np.asarray(Image.open(p).convert("RGB"),dtype=float)/255; b=np.asarray(Image.open(candidate/p.name).convert("RGB"),dtype=float)/255
        if a.shape!=b.shape:raise ValueError(f"{p}: frame dimensions differ")
        bg=a[0,0];ma=np.max(np.abs(a-bg),axis=2)>0.08;mb=np.max(np.abs(b-bg),axis=2)>0.08
        inside=binary_erosion(ma,iterations=2)&binary_erosion(mb,iterations=2)
        ca=binary_dilation(ma,iterations=1);cb=binary_dilation(mb,iterations=1)
        haus=max(float(distance_transform_edt(~ca)[cb].max()),float(distance_transform_edt(~cb)[ca].max())) if ca.any() and cb.any() else (0. if not ca.any() and not cb.any() else math.hypot(*ma.shape))
        ya=a@np.array([.2126,.7152,.0722]);yb=b@np.array([.2126,.7152,.0722])
        ex=gaussian_filter(ya,1.5);ey=gaussian_filter(yb,1.5)
        vx=gaussian_filter(ya*ya,1.5)-ex*ex;vy=gaussian_filter(yb*yb,1.5)-ey*ey;cov=gaussian_filter(ya*yb,1.5)-ex*ey
        ssim=(2*ex*ey+.01**2)*(2*cov+.03**2)/((ex*ex+ey*ey+.01**2)*(vx+vy+.03**2))
        rows.append({"frame":p.name,"interior_mean_abs_rgb":float(np.abs(a-b)[inside].mean()) if inside.any() else None,"dssim":max(0.,float((1-ssim.mean())/2)),"ink_hausdorff_px":haus})
    return rows

def compare(args):
    save(args.output,{"host":hardware(),"samples":compare_frames(args.reference,args.candidate)})

def renderers(args):
    """Render a total of 200 frames distributed across the supplied scenes."""
    if len(args.scenes)>200:
        raise ValueError("at most 200 scenes")
    if args.width%2 or args.height%2:
        raise ValueError("comparison for YUV 4:2:0 needs even dimensions")
    report={"host":hardware(),"width":args.width,"height":args.height,"scenes":[]}
    ffmpeg=os.environ.get("FFMPEG") or shutil.which("ffmpeg")
    for i,source in enumerate(args.scenes):
        out=args.output/f"{i:03}-{source.stem}"
        out.mkdir(exist_ok=False,parents=True)
        scene=out/"resolved.json"
        subprocess.run([args.bin,"compile",str(source),"-o",str(scene)],check=True,capture_output=True)
        count=200//len(args.scenes)+(i<200%len(args.scenes))
        subprocess.run([args.renderer,str(scene),str(out),str(count),str(args.width),str(args.height)],check=True)
        metrics=compare_frames(out/"cpu",out/"gpu")
        row={"source":source.name,"frames":count,"render":json.loads((out/"measurements.json").read_text()),"comparison":metrics}
        if ffmpeg:
            mp4=out/"compressed.mp4"
            filter_encode="scale=out_color_matrix=bt709:out_range=tv,format=yuv444p,colorspace=ispace=bt709:iprimaries=bt709:itrc=srgb:irange=tv:all=bt709:range=tv:format=yuv420p"
            filter_decode="colorspace=all=bt709:trc=srgb:format=yuv444p,scale=in_color_matrix=bt709:in_range=tv:out_range=pc"
            command=[ffmpeg,"-hide_banner","-loglevel","error","-y"]
            subprocess.run(command+["-framerate","24","-start_number","0","-i",str(out/"cpu/%04d.png"),"-vf",filter_encode,"-c:v","libx264","-crf","16","-color_primaries","bt709","-color_trc","bt709","-colorspace","bt709",str(mp4)],check=True)
            folder=out/"decoded";folder.mkdir()
            subprocess.run(command+["-i",str(mp4),"-vf",filter_decode,"-start_number","0",str(folder/"%04d.png")],check=True)
            row["h264_comparison"]=compare_frames(out/"cpu",folder)
        report["scenes"].append(row)
    save(args.output/"renderers.json",report)

def main():
    p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(required=True)
    b=sub.add_parser("baseline");b.set_defaults(fn=baseline);b.add_argument("corpus",type=Path);b.add_argument("output",type=Path);b.add_argument("--bin",default=str(ROOT/"target/debug/noema"));b.add_argument("--manim");b.add_argument("--scripts",type=Path);b.add_argument("--ratings",type=Path);b.add_argument("--limit",type=int);b.add_argument("--width",type=int,default=640);b.add_argument("--fps",type=int,default=12)
    s=sub.add_parser("spatial");s.set_defaults(fn=make_spatial);s.add_argument("output",type=Path);s.add_argument("--predictions",type=Path)
    c=sub.add_parser("compare");c.set_defaults(fn=compare);c.add_argument("reference",type=Path);c.add_argument("candidate",type=Path);c.add_argument("output",type=Path)
    g=sub.add_parser("renderers");g.set_defaults(fn=renderers);g.add_argument("output",type=Path);g.add_argument("scenes",type=Path,nargs="+");g.add_argument("--renderer",default=str(ROOT/"target/debug/noema-render-samples"));g.add_argument("--bin",default=str(ROOT/"target/debug/noema"));g.add_argument("--width",default=640,type=int);g.add_argument("--height",default=360,type=int)
    args=p.parse_args();args.fn(args)
if __name__=="__main__":main()
