"""Synthetic native input and real compositor screenshots in private namespaces."""
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import time

from PIL import Image, ImageChops

host = os.environ | {"WAYLAND_DISPLAY": "bd-host"}
nested = os.environ | {"WAYLAND_DISPLAY": "bd-dragon-1"}
logs = Path(os.environ["LOGS"])
target = Path(os.environ["TARGET"])
comp = os.environ["COMPPID"]
assert Path(os.environ["WORK"]).name.startswith("bd-convert-smoke.")
assert os.environ["BD_CONVERT_TEST"] == "private"


def wait(check, label):
    for _ in range(100):
        try:
            result = check()
            if result:
                return result
        except (ValueError, OSError, KeyError):
            pass
        time.sleep(.1)
    raise RuntimeError(label)


def snapshot():
    for pid in Path(f"/proc/{comp}/task/{comp}/children").read_text().split():
        env = dict(x.split(b"=",1) for x in Path(f"/proc/{pid}/environ").read_bytes().split(b"\0") if b"=" in x)
        path, token = env.get(b"BD_CONTROL_SOCKET"), env.get(b"BD_CONTROL_TOKEN")
        if not path or not token:
            continue
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(1)
            s.connect(path)
            s.sendall((json.dumps({"version":1,"token":token.decode(),"action":{"kind":"snapshot"}})+"\n").encode())
            return json.loads(s.makefile("rb").readline())
    return None


def capture(name):
    path=logs/(name+".png")
    subprocess.run([target/"debug/examples/appearance-capture",path],env=nested,check=True,timeout=5)
    return path


def command(name,*args):
    subprocess.run([target/"debug/examples/overview-input",name,*map(str,args)],env=host,check=True,timeout=4)
    time.sleep(.25)


def input_click(x,y):
    command("click",x,y)


state=wait(lambda: (s if (s:=snapshot()) and len(s.get("windows",[]))==1 else None),"converter window mapped")
assert state["windows"][0].get("geometry")
time.sleep(1)
first=capture("paused")
# Query only the synthetic nested compositor window in the private KWin.
query=subprocess.Popen(["busctl","--address",os.environ["DBUS_SESSION_BUS_ADDRESS"],"call","org.kde.KWin","/KWin","org.kde.KWin","queryWindowInfo"],stdout=subprocess.PIPE)
time.sleep(.3)
input_click(720,450)
info=query.communicate(timeout=3)[0].decode()
assert '"caption" s "Baby Dragon nested compositor"' in info
g={k:float(re.search(rf'"{k}" d (-?[0-9.]+)',info)[1]) for k in ("x","y","width","height")}
assert g["width"]==state["output_width"]
offset=(g["x"],g["y"]+g["height"]-state["output_height"])
geom=state["windows"][0]["geometry"]
# Verify the options anchor opens and dismisses without disturbing the queue.
def click_app(x,y):
    input_click(offset[0]+geom["x"]+x,offset[1]+geom["y"]+y)
click_app(geom["width"]-129,21)
opened=capture("options")
click_app(geom["width"]-400,200)
dismissed=capture("dismissed")
crop=(geom["x"]+geom["width"]-370,geom["y"]+48,geom["x"]+geom["width"]-112,geom["y"]+300)
def pixels(path):
    return Image.open(path).convert("RGB").crop(crop)
assert ImageChops.difference(pixels(first),pixels(opened)).getbbox(),"Options menu did not open"
assert not ImageChops.difference(pixels(first),pixels(dismissed)).getbbox(),"Options menu did not dismiss"
# Inspect the actual reviewed destinations, then click Convert.
input_click(offset[0]+geom["x"]+100,offset[1]+geom["y"]+geom["height"]-32)
capture("reviewed")
album=Path(os.environ["WORK"])/"Demo Album"
assert not list(album.glob("*.mp3")),"review wrote media"
input_click(offset[0]+geom["x"]+242,offset[1]+geom["y"]+geom["height"]-32)
wait(lambda: len(list(album.glob("*.mp3")))==4,"four tracks were not converted")
time.sleep(.5)
capture("converted")
print("PASS real native window reviewed and converted four tracks through pointer clicks")
