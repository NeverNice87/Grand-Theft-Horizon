"""Generate Open Sans SemiBold sprites. Match the small glyphs to 2160p sizing."""
from pathlib import Path
from math import sin, cos, radians
from subprocess import run
out=Path('assets/race')
out.mkdir(exist_ok=True)
def save(name,w,h,body):
    # A large master. The mod filters it to the exact on-screen size.
    scale=8
    factor=4
    width,height=round(w*factor),round(h*factor)
    svg=f'<svg xmlns="http://www.w3.org/2000/svg" width="{w*scale}" height="{h*scale}" viewBox="0 0 {w} {h}"><g fill="white" text-anchor="middle" font-family="Open Sans" font-weight="600">{body}</g></svg>'
    png=run(['rsvg-convert'],input=svg.encode(),stdout=-1,check=True).stdout
    run(['magick','png:-','-filter','Lanczos','-resize',f'{width}x{height}!','-strip','PNG32:'+str(out/(name+'.png'))],input=png,check=True)
def text(x,y,label,z):
    return f'<text x="{x}" y="{y}" font-size="{z}">{label}</text>'
for c in '0123456789NR-':
    save(c,48,72,text(24,56,c,56))
    if c.isdigit():
        # Odometer digits, at exactly the size they are drawn.
        save('trip'+c,14.4,19.2,text(7.2,16,c,17.6))
for c in 'MA':
    save(c,24,24,text(12,18,c,17))
for name,label in [('km','km/h'),('mi','mph'),('rpm','× 1000 RPM'),('steer','STEER'),('brk','BRK'),('gas','GAS'),('trip','TRIP'),]:
    save(name,100,24,text(50,18,label,16))
for name,label in [('tripkm','km'),('tripmi','mi')]:
    save(name,71.875,17.25,text(35.94,12.94,label,11.5))
for name,step,n in [('metric',40,8),('imperial',20,10),('tach',1,8),('tach4',1,4),('tach12',2,6),('tach16',2,8),('tach40',5,8),('tach5',1,5),('tach6',1,6),('tach7',1,7),('tach9',1,9),('tach10',1,10)]:
    s=''
    for i in range(5*n+1):
        a=radians(-135+270*i/(5*n))
        def point(r): return 120+sin(a)*r,120-cos(a)*r
        x,y=point(108)
        u,v=point(103 if i%5 else 97)
        s+=f'<path d="M{x} {y} L{u} {v}" stroke="white" stroke-width="{1.1 if i%5 else 1.9}"/>'
        if i%5==0:
            x,y=point(81)
            s+=text(x,y+5,step*i//5,14 if step>=20 else 16)
    save(name,240,240,s)

# Idle masks share the Classic silhouettes without the dark edge.
for name,transform in [('idle-left',''),('idle-right','translate(24 0) scale(-1 1)')]:
    save(name,32,25,f'<g transform="scale(1.333333 1.388889) {transform}"><path d="M1.7 9 L11 1.7 V6.2 H22.5 V11.8 H11 V16.3 Z"/></g>')
save('idle-light',34,27,'<g transform="scale(1.36 1.421053)"><path fill-rule="evenodd" d="M12 2 C18 2 23.5 4 23.5 9.5 C23.5 15 18 17 12 17 C10.5 14 10.5 5 12 2 Z M14 5 C18 5 20.5 6.5 20.5 9.5 C20.5 12.5 18 14 14 14 C13.5 12 13.5 7 14 5 Z M1.5 5 L9 3 V5.4 L1.5 7.4 Z M1.5 10 L9 8 V10.4 L1.5 12.4 Z M1.5 15 L9 13 V15.4 L1.5 17.4 Z"/></g>')

# Center cluster, gear and condition indicators.
for c in '0123456789NR-':
    save('gear'+c,54,81,text(27,63,c,63))
# cluster.png comes from tools/cluster.svg.
save('motor',36,32,'<path d="M4 11h3V8h9V5h-5V3h14v2h-6v3h8v4h3V9h3v13h-3v-4h-3v8H12l-5-5H4v-3H2v4H0V9h2v5h2Z"/>')
save('pump',32,32,'<path fill-rule="evenodd" d="M5 28V4h15v24H5M8 7v7h9V7ZM20 14h4v8h2V11l-4-4V4l7 7v12h-7v-7h-2Z"/>')
