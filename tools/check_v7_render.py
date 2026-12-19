"""Compare the native icon renderer with exact samples from the v7 web player.

This is an optional maintenance test. The reference atlas stays in a temporary
directory, and is never linked into the app or checked into the repository.
"""
import argparse
import base64
import os
from pathlib import Path
import subprocess
import tempfile

from playwright.sync_api import sync_playwright

from sync_v7_icons import ROOT, DEFAULT_LIBRARY, role_map

SAMPLE = r"""async keys=>{
    const W=48,H=48, cols=7;
    const root=document.createElementNS('http://www.w3.org/2000/svg','svg');
    root.setAttribute('width',W*cols);root.setAttribute('height',H*keys.length)
    function add(s,x,y){
       const el=s.cloneNode(true)
       el.setAttribute('width',W);el.setAttribute('height',H)
       el.setAttribute('x',W*x);el.setAttribute('y',H*y)
       el.setAttribute('style','color:#000')
       el.querySelectorAll('style').forEach(t=>t.remove())
       const prefix='c'+x+'x'+y+'-'
       el.querySelectorAll('*').forEach(t=>{
         if(t.id)t.id=prefix+t.id;
         for(const attr of ['mask','clip-path']){
          if(t.hasAttribute(attr))t.setAttribute(attr,t.getAttribute(attr).replace('url(#','url(#'+prefix))
         }
       })
       root.append(el)
    }
    keys.forEach((key,y)=>{
       const o=dict[key];
       add(mount(picture(o,0,false)),0,y)
       const g=newGesture(o,0,choose(o))
       const live=mount(g.svg);live.querySelector('style')?.remove()
       const p=TocoMotion.bind(live), n=Math.ceil(g.ms*(g.back?2:1)*60/1000)
       ;[0,.21,.39,.58,.77,1].forEach((t,i)=>{
          const u=Math.round(t*n)/n,f=g.back?1-Math.abs(2*u-1):u;
          p.seek(g.reverse?1-f:f)
          add(live,i+1,y)
       })
       p.destroy()
    })
    const url=URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(root)],{type:'image/svg+xml'}))
    const img=new Image();img.src=url;await img.decode()
    const can=document.createElement('canvas');can.width=W*cols;can.height=H*keys.length
    const ctx=can.getContext('2d',{willReadFrequently:true});ctx.drawImage(img,0,0);URL.revokeObjectURL(url);
    return keys.map((key,y)=>Array.from({length:cols},(_,x)=>{
      const rgba=ctx.getImageData(x*W,y*H,W,H).data;
      return btoa(String.fromCharCode(...rgba.filter((v,k)=>k%4===3)))
    }))
  }"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--library", type=Path, default=DEFAULT_LIBRARY)
    parser.add_argument("--chrome", default=os.environ.get("CHROME_PATH") or
                        (r"C:\Program Files\Google\Chrome\Application\chrome.exe" if os.name == "nt" else None))
    args = parser.parse_args()
    site = args.library.resolve() / "dist/图标库.html"
    items = list(role_map(ROOT, args.library).items())
    with tempfile.TemporaryDirectory(prefix="toco-ref-") as tmp:
        ref = Path(tmp) / "alpha.bin"
        with sync_playwright() as m, ref.open("wb") as stream:
            browser = m.chromium.launch(headless=True, executable_path=args.chrome)
            page = browser.new_page()
            page.goto(site.as_uri(), timeout=60000)
            for i in range(0, len(items), 14):
                batch = items[i:i+14]
                samples = page.evaluate(SAMPLE, [key for _, key in batch])
                for (role, _), lines in zip(batch, samples, strict=True):
                    buf = b"".join(map(base64.b64decode, lines))
                    assert len(buf) == 48*48*7
                    stream.write(role.encode("ascii") + b"\0" + buf)
            browser.close()
        subprocess.run(
            ["cargo", "test", "--locked", "every_reader_track", "--", "--nocapture"],
            cwd=ROOT, env={**os.environ, "TOCO_ICON_REFERENCE": str(ref)}, check=True,
        )


if __name__ == "__main__":
    main()
