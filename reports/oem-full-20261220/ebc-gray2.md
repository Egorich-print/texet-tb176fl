# Режим 6 и AUTO: сравнение кодов перехода

**G61.** OEM IMG v1.0 +0x67E40, SHA-256 ядра 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c. ARM VA C05A0B6C — распаковка; C05A0B80–98 — выделение n×64 байт и вызов gray2_data_change C05A0768–07C4. За фазу читаются два LE32 A,B, записываются 16 слов. Для исходного уровня j слово содержит пару A[2j+1:2j] в битах 1:0 и B[2j+1:2j] в 31:30. ASR и сдвиг влево на 30 оставляют только нужные два бита B. В отличие от [AUTO](ebc-lut-merge.md), биты 29:2 нулевые.

**G62.** Для [условия check_part_mode](ebc-part-mode.md) есть 30 изменяющихся пар к 0 или 15 и 16 неизменных. Применяя к LUT режима 6 [индексацию AUTO](ebc-auto-pixels.md), на архиве платы получаем совпадение всех 16882 кодов (46 × 367 фаз по 14 диапазонам). Для 0→0 и 15→15 нули подтверждены на данных; остальные неизменные уровни дают ноль по построению. При 22 °C — 22 фазы, 176 → 1408 Б. Это сравнение при одинаковом индексе фазы, не доказательство индексации аппаратным EBC, длительности или тождества физического результата. RKF отдельный от IMG.

Диапазон °C, фаз, сравнений, SHA-256 развёрнутой LUT режима 6:

~~~text
0–2 49 2254 c2c74c758ed1e9334a8419efc2679cc8250f2f48c7eaca69f0e7f6b43e1cdc31
3–5 42 1932 13d344f6e8b67473f7d0cc9a70345751a1111d11b946108753cc32f5bc5c1bdb
6–8 38 1748 29945dadefd2ba3099b13054843f60612d620706b78d8b5801317f383737df5a
9–11 38 1748 824d110b64cdce751543ecda363d5569df043be08b1056a3b9ce6f3a82bc0c93
12–14 29 1334 6b6f076dbff5ead15d1fd4c067c8e4ce095550ad7a5a2f17eb9da00c2b60fe2e
15–17 25 1150 2a3cbc692dd7aecd630994c4edaa0dd69a881602e5793783adcba938941db57c
18–20 22 1012 3677bb3265c2398e3155eeb9d15c75f10df7caa5e8d7170f0fffec94610e6474
21–23 22 1012 f4e5bc8cf7b8bf1bfc1cfbe8d927baf5d171831082688df2c814f1a52f488490
24–26 22 1012 76947ba2c943c01035e9a96b1e2b2a018f8887f26b57139cd22e2bf041863d0f
27–29 18 828 7c9956a30a9a90d5ace5d8892bd7971ca91676b01fcc1fd1b1185a5f64aab165
30–32 17 782 d389b5c781c9a5c4b0dfca0a61f25902ddd347e294b4dfe93c1f12a8a9bf6b4f
33–37 15 690 5866ca58c991fbbf18fda5bcd3676fe993d84df9d767ee77a680a9fd4f6276ad
38–42 15 690 656f0bb0ba05a47b8c3731e96d578df4936d611e023cd04c417c76b91167c0ad
43–49 15 690 8bfa5607d8b2abffb1508198e0a01597988a9d84f5aa95f576a7561291694d6a
~~~

**G63.** Воспроизведение из корня проекта, с проверкой SHA архива, дерева и сжатых записей:

~~~bash
python3 -B - <<'PY'
import sys,struct,hashlib,heapq
sys.path.insert(0,'tools/kernel-recover');import zip_ref as z
sha=lambda x:hashlib.sha256(x).hexdigest()
r=open('research/eink/artifacts/waveform-tb176fl-board.rkf','rb').read()
assert sha(r)=='e9c3b97d4eb1a9694d1fdf06ce850c4b556842d83d6119893b3f8e971d8ddea7'
u=lambda p:struct.unpack_from('<I',r,p)[0]
w=[u(0x6d0+4*i)^(0xaa55aa55,0x55aa55aa)[i%2] for i in range(256)]
assert sum(w)==76743
t=z.zip_init(w);h=[(v,i) for i,v in enumerate(w)];heapq.heapify(h);codes={510:''}
for i in range(256,511):
 a,x=heapq.heappop(h);b,y=heapq.heappop(h);assert t[i][2:]==[x,y];heapq.heappush(h,(a+b,i))
for i in range(510,255,-1):
 for b,x in enumerate(t[i][2:]):codes[x]=codes[i]+str(b)
O=sorted(u(p+4*i) for p in range(0x1d0,0x600,256) for i in range(14))+[0x9714]
assert len(set(O))==71
D=dict(zip(O,O[1:]))
def get(p,i,n):
 q=u(p+4*i);s=r[q+4:D[q]];d=z.zip_decode(s,n*r[q],t);assert len(d)==n*r[q]
 bits=''.join(format(x,'08b') for x in s);enc=''.join(codes[x] for x in d)
 assert bits.startswith(enc)
 assert len(bits)==(len(enc)//32+1)*32
 assert not any(int(x) for x in bits[len(enc):])
 assert z.zip_encode(d,w,t).ljust(len(s),bytes(1))==s
 return d,len(bits)-len(enc)
th=list(r[0xd0:0xde])+[50]
for i in range(14):
 m,l=get(0x2d0,i,64);s,k=get(0x5d0,i,8);out=bytearray(m);assert len(s)*8<=len(m)
 for f,(a,b) in enumerate(struct.iter_unpack('<II',s)):
  for j in range(16):
   p=64*f+4*j;v=struct.unpack_from('<I',m,p)[0]
   struct.pack_into('<I',out,p,(v&0x3ffffffc)|((a>>(2*j))&3)|(((b>>(2*j))&3)<<30))
   assert out[p]&3==(s[8*f+j//4]>>(2*(j%4)))&3
   assert out[p+3]>>6==(s[8*f+4+j//4]>>(2*(j%4)))&3
 expanded=bytearray();checks=0
 for f,(a,b) in enumerate(struct.iter_unpack('<ii',s)):
  for j in range(16):
   x=(((a>>(2*j))&3)|((b>>(2*j))<<30))&0xffffffff
   y=struct.unpack_from('<I',out,64*f+4*j)[0]
   assert x==y&0xc0000003
   expanded.extend(struct.pack('<I',x))
   for target in {0,15,j}:
    assert (x>>(2*target))&3==(0 if j==target else (y>>(2*target))&3)
    checks+=1
 print(f'{th[i]}–{th[i+1]-1}',len(s)//8,checks,sha(expanded))
PY
~~~
