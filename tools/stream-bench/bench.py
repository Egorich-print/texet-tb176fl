import time, zlib, random, struct

W,H = 600,800

def gen_text_1bit(seed=1):
    random.seed(seed)
    buf = bytearray((W*H+7)//8)
    # lines of text: horizontal runs
    for y in range(0,H,16):
        for x in range(0,W,8):
            if random.random()<0.35:
                idx=(y*W+x)//8
                if idx < len(buf):
                    buf[idx]=0xFF
    return bytes(buf)

def gen_image_1bit(seed=2):
    random.seed(seed)
    return bytes(random.randrange(256) for _ in range((W*H+7)//8))

def pack_4bit_to_bytes(pixels):
    # pixels: list of 0..15 length W*H
    out=bytearray((len(pixels)+1)//2)
    for i in range(0,len(pixels),2):
        hi=pixels[i]
        lo=pixels[i+1] if i+1<len(pixels) else 0
        out[i//2]=(hi<<4)|lo
    return bytes(out)

def gen_text_4bit(seed=3):
    random.seed(seed)
    pix=[]
    for _ in range(W*H):
        pix.append(0 if random.random()<0.85 else random.randrange(1,16))
    return pack_4bit_to_bytes(pix)

def gen_image_4bit(seed=4):
    random.seed(seed)
    return pack_4bit_to_bytes([random.randrange(16) for _ in range(W*H)])

def rle_encode(data):
    out=bytearray()
    i=0;n=len(data)
    while i<n:
        j=i
        while j<n and data[j]==data[i] and j-i<255: j+=1
        run=j-i
        if run>=3:
            out += bytes([0, data[i], run])
            i=j
        else:
            out.append(data[i]); i+=1
    return bytes(out)

def delta_size(prev,cur):
    x=0
    for a,b in zip(prev,cur):
        if a!=b: x+=1
    return x  # changed bytes count (1 byte per changed)

def tiles_changed(prev,cur,tw=40,th=50):
    ntiles=0
    for ty in range(0,H,th):
        for tx in range(0,W,tw):
            changed=False
            for y in range(ty,min(ty+th,H)):
                for x in range(tx,min(tx+tw,W)):
                # operate on packed? approximate by byte index
                    pass
            ntiles+=1
    # approximate: count tiles with any differing packed byte
    packed_prev=prev; packed_cur=cur
    # tile covers tw*th pixels -> bytes
    bpp = 1  # byte per? for 1-bit, 8 pixels per byte; approximate with whole bytes
    changed_tiles=0
    total_tiles=0
    for ty in range(0,H,th):
        for tx in range(0,W,tw):
            total_tiles+=1
            # region bytes
            i0=(ty*W+tx)//8
            i1=((min(ty+th,H)*W)+min(tx+tw,W))//8+1
            if packed_prev[i0:i1]!=packed_cur[i0:i1]:
                changed_tiles+=1
    return changed_tiles,total_tiles

def bench(name,data):
    t0=time.perf_counter()
    r=rle_encode(data)
    t1=time.perf_counter()
    z=zlib.compress(data,9)
    t2=time.perf_counter()
    return name, len(data), len(r), (t1-t0)*1000, len(z), (t2-t1)*1000

results=[]
for label,gen in [("text1",gen_text_1bit),("image1",gen_image_1bit)]:
    d=gen()
    n,orig,rle,rt,zlibz,zt=bench(label,d)
    results.append((label,"1bit (packed)",orig,rle,rt,zlibz,zt))

# 4-bit
for label,gen in [("text4",gen_text_4bit),("image4",gen_image_4bit)]:
    d=gen()
    n,orig,rle,rt,zlibz,zt=bench(label,d)
    results.append((label,"4bit (packed)",orig,rle,rt,zlibz,zt))

# delta
prev1=gen_text_1bit(); cur1=gen_text_1bit(5)
print("delta changed bytes text1:", delta_size(prev1,cur1), "of", len(prev1))

# tiles
ct,tot=tiles_changed(prev1,cur1)
print("tiles changed text1:", ct, "of", tot)

print("\nlabel   fmt   orig_bytes  rle_bytes  rle_ms  zlib_bytes  zlib_ms")
for r in results:
    print(r[0], r[1], r[2], r[3], round(r[4],2), r[5], round(r[6],2))
