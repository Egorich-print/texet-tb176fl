"""Fixed-camera pair. Pillow; corners in panel TL TR BR BL order (raw pixel edges).
Run with no arguments for a numeric self-test. No hardware verdict.
"""
import argparse
import json
from pathlib import Path
from PIL import Image
from score import read_pgm, score, WIDTH as W, HEIGHT as H


def rectify(im, xy):
    p = list(zip(xy[::2], xy[1::2]))
    if len(p) != 4 or any(not (0 <= x <= im.width and 0 <= y <= im.height) for x,y in p):
        raise ValueError('four in-frame corners required')
    for i, (x,y) in enumerate(p):
        a,b = p[i-1]
        c,d = p[(i+1)%4]
        if (x-a)*(d-y) <= (y-b)*(c-x):
            raise ValueError('corners must form a clockwise convex quadrilateral')
    # Unit square to camera plane, then scale output coordinates.
    (x,y),(r,s),(t,u),(v,w) = p
    dx,dy = x-r+t-v, y-s+u-w
    det = (r-t)*(w-u)-(v-t)*(s-u)
    g = (dx*(w-u)-dy*(v-t))/det
    h = (dy*(r-t)-dx*(s-u))/det
    coeff = ((r-x+g*r)/W,(v-x+h*v)/H,x,(s-y+g*s)/W,(w-y+h*w)/H,y,g/W,h/H)
    return im.convert('L').transform((W,H),Image.Transform.PERSPECTIVE,coeff,
                                     Image.Resampling.BILINEAR).tobytes()


def patterns():
    # Each digit encodes old and new white bits. 0 BB, 1 BW, 2 WB, 3 WW.
    grid = ('332313','203302','130231','312033','023132','330203','132301','303123')
    cells = bytes(int(row[x//100]) for row in grid for _ in range(100) for x in range(W))
    return tuple(bytes(255*((c>>bit)&1) for c in cells) for bit in (1,0))


def compare(a,b,old,new):
    delta = [y-x for x,y in zip(old,new)]
    result = score(a,b,delta,W,H)
    if set(old+new) <= {0,255}:
        sums, counts = [0]*4, [0]*4
        for x,y,i,j in zip(a,b,old,new):
            k = 2*bool(i)+bool(j)
            sums[k] += y-x
            counts[k] += 1
        result['raw_gray_change'] = {name:s/n for name,s,n in zip(('BB','BW','WB','WW'),sums,counts) if n}
    return result


def check():
    a,b = patterns()
    corners = [0,0,W,0,W,H,0,H]
    assert rectify(Image.frombytes('L',(W,H),a),corners) == a
    for x,y,r in [(a,b,1),(b,a,-1),(a,a,None)]:
        got = compare(x,y,a,b)
        assert got['correlation'] == r and len(got['raw_gray_change']) == 4
        print(json.dumps(got))
    # Trapezoid: top width 600, bottom 300; halfway maps to y=533.33.
    ramp = Image.frombytes('L',(W,H),bytes(y//4 for y in range(H) for _ in range(W)))
    warped = rectify(ramp,[0,0,W,0,450,H,150,H])
    assert abs(warped[400*W+300]-133)<=1
    try:
        rectify(ramp,[0,0,W,H,W,0,0,H])
    except ValueError:
        return
    raise AssertionError('crossed corners accepted')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('photos',nargs='*',type=Path,help='before after; same fixed camera')
    parser.add_argument('--corners',nargs=8,type=float,help='TL TR BR BL, x y pairs')
    parser.add_argument('--home',type=Path,help='white reset to Home PGM instead of two diagnostic patterns')
    args = parser.parse_args()
    if not args.photos and not args.corners and not args.home:
        check()
    elif len(args.photos)!=2 or not args.corners:
        parser.error('need two photos and --corners')
    else:
        with Image.open(args.photos[0]) as a, Image.open(args.photos[1]) as b:
            if a.size != b.size:
                parser.error('camera frame dimensions differ')
            refs = (bytes([255])*(W*H),read_pgm(args.home)) if args.home else patterns()
            print(json.dumps(compare(rectify(a,args.corners),rectify(b,args.corners),*refs)))
