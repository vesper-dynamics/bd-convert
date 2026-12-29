import json, subprocess, sys
def probe(path):
    return json.loads(subprocess.check_output(["ffprobe","-v","error","-show_streams","-show_format","-of","json",path]))
a,b=map(probe,sys.argv[1:])
assert next(s for s in b["streams"] if s["codec_type"]=="audio")["codec_name"]=="mp3"
assert next(s for s in b["streams"] if s["codec_type"]=="audio")["sample_rate"]=="44100"
assert abs(float(a["format"]["duration"])-float(b["format"]["duration"]))<.15
tags={k.lower():v for k,v in b["format"]["tags"].items()}
for key in ["title","artist","album","track","genre","comment"]:
    assert tags[key]=={k.lower():v for k,v in a["format"]["tags"].items()}[key],(key,tags)
assert any(s["disposition"]["attached_pic"] for s in b["streams"])
def cover(path):
    return subprocess.check_output(["ffmpeg","-nostdin","-v","error","-i",path,"-map","0:v:0","-c","copy","-f","image2pipe","-"])
assert cover(sys.argv[1])==cover(sys.argv[2])
print("PASS MP3 codec, sample rate, duration, six tags, byte-exact embedded cover")
