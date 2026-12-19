// Evaluated in the built v7 library by sync_v7_icons.py. The web player is
// the only interpreter of the authoring curves, including legacy pair tracks.
// Exports BOTH Outline (j=0) and Solid (j=2) rest + motion frames sharing one interned path table!
(keys) => {
    const round = x => +x.toFixed(6);
    function pathData(el) {
        const n = k => Number(el.getAttribute(k));
        switch (el.localName) {
        case 'path':
            return el.getAttribute('d');
        case 'circle': {
            const x = n('cx'), y = n('cy'), r = n('r');
            if (r <= 0) return '';
            const a = 'A' + r + ' ' + r + ' 0 1 0 ';
            return 'M' + (x-r) + ' ' + y + a + (x+r) + ' ' + y + a + (x-r) + ' ' + y + 'Z';
        }
        case 'ellipse': {
            const x = n('cx'), y = n('cy'), rx = n('rx'), ry = n('ry');
            if (rx <= 0 || ry <= 0) return '';
            const a = 'A' + rx + ' ' + ry + ' 0 1 0 ';
            return 'M' + (x-rx) + ' ' + y + a + (x+rx) + ' ' + y + a + (x-rx) + ' ' + y + 'Z';
        }
        case 'rect': {
            const x=n('x'), y=n('y'), w=n('width'), h=n('height');
            if (w <= 0 || h <= 0) return '';
            const r=Math.min(n('rx') || n('ry'),w/2), s=Math.min(n('ry') || n('rx'),h/2);
            const a=r*s ? 'A'+r+' '+s+' 0 0 1 ' : 'L';
            const X=x+w, Y=y+h;
            return 'M'+(x+r)+' '+y+'H'+(X-r)+a+X+' '+(y+s)+'V'+(Y-s)+a+(X-r)+' '+Y
                 + 'H'+(x+r)+a+x+' '+(Y-s)+'V'+(y+s)+a+(x+r)+' '+y+'Z';
        }
        case 'line':
            return 'M' + n('x1') + ' ' + n('y1') + 'L' + n('x2') + ' ' + n('y2');
        case 'polyline':
        case 'polygon': {
            const pts = (el.getAttribute('points') || '').trim().split(/[\s,]+/).map(Number);
            if (pts.length < 4) return '';
            let d = 'M' + pts[0] + ' ' + pts[1];
            for (let i = 2; i + 1 < pts.length; i += 2) d += 'L' + pts[i] + ' ' + pts[i+1];
            return el.localName === 'polygon' ? d + 'Z' : d;
        }
        default:
            throw Error('Unsupported element '+el.localName);
        }
    }

    function compile(key) {
        const o=dict[key], paths=[], index=new Map();
        if (!o) throw Error('Missing icon key in library: '+key);
        function intern(d) {
            if (!index.has(d)) {
                index.set(d, paths.length);
                paths.push(d);
            }
            return index.get(d);
        }
        function frame(svg) {
            const out=[];
            function visit(el, parent, style, masking=false) {
                if (['defs','style','title','desc','metadata'].includes(el.localName)) return;
                const get=k=>el.getAttribute(k);
                const opacity=Number(get('opacity') ?? 1);
                if (!opacity || get('display')==='none') return;
                const fill=get('fill')||style.fill, stroke=get('stroke')||style.stroke;
                const fillRule=get('fill-rule')||style.fillRule;
                const width=+(get('stroke-width')??style.width);
                const matrix=DOMMatrix.fromMatrix(parent);
                const transforms=el.transform?.baseVal;
                // Do not consolidate() on live nodes. It would change the next sample.
                for (let i=0;i<(transforms?.numberOfItems||0);i++)
                    matrix.multiplySelf(transforms.getItem(i).matrix);
                const affine=[matrix.a,matrix.b,matrix.c,matrix.d,matrix.e,matrix.f].map(round);
                const ref=name=>{
                    const value=get(name);
                    if (!value) return null;
                    const def=svg.querySelector('#'+CSS.escape(value.slice(5,-1)));
                    if(!def) throw Error(key+': missing '+value);
                    return def;
                };
                const mask=ref('mask'), clip=ref('clip-path');
                if (clip) {
                    if(clip.children.length!==1 || clip.firstElementChild.hasAttribute('transform'))
                        throw Error(key+': unsupported clip');
                    out.push({Clip:[intern(pathData(clip.firstElementChild)),affine]});
                }
                if (mask || opacity!==1) out.push({Layer:round(opacity)});
                if (el.localName==='g' || el.localName==='svg') {
                    for(const child of el.children) visit(child,matrix,{fill,stroke,width,fillRule},masking);
                } else {
                    const d=pathData(el);
                    if (d) {
                        const id=intern(d);
                        if(fill!=='none' && !(masking && fill==='white')) {
                            if (fillRule === 'evenodd') {
                                out.push({FillEvenOdd:[id,affine]});
                            } else {
                                out.push({Fill:[id,affine]});
                            }
                        }
                        if(stroke!=='none' && width>0 && !(masking && stroke==='white')) {
                            const pattern=get('stroke-dasharray');
                            if(pattern && pattern!=='none') {
                                const unit=+get('pathLength') ? el.getTotalLength()/Number(get('pathLength')) : 1;
                                const segments=pattern.trim().split(/[ ,]+/).map(v=>round(Number(v)*unit));
                                if(segments.some(n=>n<=0 || !Number.isFinite(n))) throw Error(key+': bad dash');
                                out.push({Dash:[id,affine,width,round(Number(get('stroke-dashoffset'))*unit),segments]});
                            } else out.push({Stroke:[id,affine,width]});
                        }
                    }
                }
                if (mask) {
                    if(mask.firstElementChild.getAttribute('fill')!=='white')
                        throw Error(key+': expected white mask base');
                    out.push('Cut');
                    for (const child of [...mask.children].slice(1))
                        visit(child,matrix,{fill:'black',stroke:'none',width:1,fillRule:'nonzero'},true);
                    out.push('End');
                }
                if(mask || opacity!==1) out.push('End');
                if(clip) out.push('End');
            }
            visit(svg,new DOMMatrix(),{fill:'black',stroke:'none',width:1,fillRule:'nonzero'});
            return out;
        }

        function sampleGesture(lookIdx) {
            const type=choose(o);
            const gesture=newGesture(o,lookIdx,type);
            if (!gesture || !gesture.svg) return null;
            const live=mount(gesture.svg);
            live.querySelectorAll('style').forEach(node=>node.remove());
            let player;
            try {
                player=TocoMotion.bind(live);
            } catch (_) {
                return null;
            }
            if (!player) return null;
            const ms=gesture.ms*(gesture.back ? 2 : 1), count=Math.ceil(ms*60/1000), frames=[];
            for(let i=0;i<=count;i++) {
                const progress=gesture.back ? 1-Math.abs(2*i/count-1) : i/count;
                player.seek(gesture.reverse ? 1-progress : progress);
                frames.push(frame(live));
            }
            player.destroy();
            return {ms, frames};
        }

        const source=picture(o,0,false);
        const idle=frame(mount(source));
        const outlineSample=sampleGesture(0);
        if (!outlineSample) throw Error('No outline motion for '+key);

        let solid_idle = [];
        let solid_frames = [];
        if (o.solid) {
            const solidSrc = picture(o, 2, false);
            solid_idle = frame(mount(solidSrc));
            try {
                const solidSample = sampleGesture(2);
                if (solidSample && solidSample.frames.length > 0) {
                    solid_frames = solidSample.frames;
                }
            } catch (_) {
                solid_frames = [];
            }
        }
        return {
            source,
            scene: {
                ms: outlineSample.ms,
                paths,
                idle,
                frames: outlineSample.frames,
                solid_idle,
                solid_frames,
            },
        };
    }
    return keys.map(compile);
}
