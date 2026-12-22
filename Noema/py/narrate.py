"""Bind local speech or recorded clips to narration_span IDs, then re-solve and mux."""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

RATE=24000
def call(*args):
    subprocess.run([str(x) for x in args],check=True)

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("source",type=Path);parser.add_argument("narration",type=Path,help="JSON mapping span IDs to text or {file:...}");parser.add_argument("output",type=Path);parser.add_argument("--voice",default="Samantha" if sys.platform=="darwin" else "en");parser.add_argument("--noema",default=str(Path(__file__).resolve().parents[1]/"noema"));parser.add_argument("--fps",default=24,type=int);parser.add_argument("--width",default=960,type=int)
    args=parser.parse_args();out=args.output.resolve();out.parent.mkdir(parents=True,exist_ok=True)
    ffmpeg=os.getenv("FFMPEG") or shutil.which("ffmpeg") or Path(__file__).resolve().parents[1]/"build/bin/ffmpeg"
    narration=json.loads(args.narration.read_text());quiet=["-hide_banner","-loglevel","error","-y"]
    with tempfile.TemporaryDirectory(prefix="noema-speech-") as folder:
        tmp=Path(folder);sem=tmp/"sem.json";ir=tmp/"scene.json";anchors_file=tmp/"anchors.json"
        call(args.noema,"compile",args.source,"--semantic","-o",sem)
        call(args.noema,"compile",args.source,"-o",ir)
        source=json.loads(sem.read_text());silent=json.loads(ir.read_text())
        links={c["narration_span"]:c["id"] for b in source["beats"] for c in b["cues"] if c["narration_span"]}
        if not narration or set(narration)-set(links):raise ValueError("narration includes unknown spans or is empty")
        times={c["id"]:c for c in silent["cues"]};anchors={};pcm={}
        for idx,(span,entry) in enumerate(narration.items()):
            if isinstance(entry,dict):audio=(args.narration.parent/entry["file"]).resolve()
            else:
                audio=tmp/f"{idx}.aiff"
                if sys.platform=="darwin":call("say","-v",args.voice,"-o",audio,"--",entry)
                else:
                    audio=tmp/f"{idx}-tts.wav";call("espeak-ng","-v",args.voice,"-w",audio,"--",entry)
            wav=tmp/f"{idx}.wav";call(ffmpeg,*quiet,"-i",audio,"-ac","1","-ar",RATE,"-c:a","pcm_s16le",wav)
            with wave.open(str(wav),"rb") as f:pcm[span]=f.readframes(f.getnframes())
            start=times[links[span]]["start"];duration=len(pcm[span])/(RATE*2)
            if duration<=0:raise ValueError(f"empty audio for {span}")
            anchors[span]={"start":start,"end":start+duration}
        anchors_file.write_text(json.dumps(anchors));call(args.noema,"compile",args.source,"--anchors",anchors_file,"-o",ir)
        resolved=json.loads(ir.read_text());times={c["id"]:c for c in resolved["cues"]}
        # Files are streamed in timeline order; silence padding costs constant memory.
        wav=tmp/"narration.wav";cursor=0
        with wave.open(str(wav),"wb") as track:
            track.setnchannels(1);track.setsampwidth(2);track.setframerate(RATE)
            for span in sorted(narration,key=lambda s:times[links[s]]["start"]):
                c=times[links[span]];start=round(c["start"]*RATE);end=round(c["end"]*RATE);data=pcm[span]
                if start<cursor:raise ValueError(f"parallel narration spans collide at {span}")
                while cursor<start:
                    n=min(RATE,start-cursor);track.writeframesraw(bytes(2*n));cursor+=n
                capacity=end-start
                if len(data)//2>capacity:
                    ratio=len(data)/(2*capacity)
                    # atempo accepts [0.5,100], cascade in the speech-quality range.
                    filters=[]
                    while ratio>2:filters.append("atempo=2");ratio/=2
                    filters.append(f"atempo={ratio:.9f}")
                    p=subprocess.run([str(ffmpeg),*quiet,"-f","s16le","-ar",str(RATE),"-ac","1","-i","pipe:0","-af",",".join(filters),"-f","s16le","pipe:1"],input=data,capture_output=True,check=True);data=p.stdout[:2*capacity]
                track.writeframesraw(data);cursor+=len(data)//2
        env={**os.environ,"FFMPEG":str(ffmpeg)}
        subprocess.run([args.noema,"export",str(ir),"--audio",str(wav),"--fps",str(args.fps),"--width",str(args.width),"-o",str(out)],check=True,env=env)
        print(json.dumps({"video":str(out),"anchors":anchors,"cues":times},ensure_ascii=False))
if __name__=="__main__":main()
