# Режимы 2 и 12: две активные позиции LUT

**TL1.** По [LF1](ebc-lut-families.md) OEM epd_lut_data_get (ARM VA C05A0D54, zip_decode C05A0E00) выбирает шкалу 110 и таблицу 3D0 для обоих режимов. Ядро IMG +0x67E40, SHA-256 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c. Проверен отдельный архив платы, не извлечение из IMG.

**TL2.** При адресации [AP3](ebc-auto-pixels.md) слово j, пара k: во всех 14 записях только (0,15) и (15,0) получают ненулевой код хотя бы в одной фазе. Остальные 254 позиции нулевые на протяжении всей записи. В сравнении использованы [правила развёртки режима 6](ebc-gray2.md). Формат: °C, фаз 3D0, фаз 5D0, активных пар режима 6, последовательности 0→15 и 15→0 по одной цифре на фазу, SHA-256 распакованной 3D0.

~~~text
0–2 22 49 30 2222222222222222222220 1111111111111111111110 498b382dc986c7a19bcdb86cf20a96bd6dff319a180dae142967dcf9cbe2e02e
3–5 20 42 30 22222222222222222220 11111111111111111110 323da258ef4fc2e342c9d3b295226dffe3b3819454c4003512b16dded97645b5
6–8 18 38 30 222222222222222220 111111111111111110 3c0d5f1879c9d4c0cb6c0b6f43cc7dbdb14484fa5ebe76f694358a6b4866c1b7
9–11 18 38 30 222222222222222220 111111111111111110 3c0d5f1879c9d4c0cb6c0b6f43cc7dbdb14484fa5ebe76f694358a6b4866c1b7
12–14 15 29 30 222222222222220 111111111111110 bc2e49d13bd4733541b7b94f2c7b333a66a2b70513ca9c687b41c785b4d22661
15–17 12 25 30 222222222220 111111111110 2f8232e88c746da4523279e612b28e61c05d9eddae98a880a3e9e61d15cee977
18–20 10 22 30 2222222220 1111111110 f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b
21–23 10 22 30 2222222220 1111111110 f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b
24–26 10 22 30 2222222220 1111111110 f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b
27–29 10 18 30 2222222220 1111111110 f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b
30–32 10 17 30 2222222220 1111111110 f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b
33–37 10 15 30 2222222220 1111111110 f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b
38–42 10 15 29 2222222220 1111111110 f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b
43–49 10 15 29 2222222220 1111111110 f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b
~~~

**TL4.** В 38–42 и 43–49 °C из 30 изменяющихся пар к крайним уровням в режиме 6 отсутствует только 1→0. Все 15 фаз этой пары нулевые и в объединённой таблице AUTO. Это не означает, что программный счётчик AUTO пропускает переход: он сравнивает уровни, а не выбранный код.

**TL3.** Проверка из корня проекта. Сравнение касается матриц, не преобразования входного изображения: выбор одной таблицы не устанавливает одинаковую работу режимов 2 и 12. Электрический смысл кодов и фактическая адресация контроллера не измерены.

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
th=list(r[0x110:0x11e])+[50]
for i in range(14):
 m,_=get(0x3d0,i,64);s,_=get(0x5d0,i,8)
 A={(j,k) for j in range(16) for k in range(16) if any((v>>(2*(k%4)))&3 for v in m[4*j+k//4::64])}
 B={(j,k) for j in range(16) for k in (0,15) if any((v>>(2*(j%4)))&3 for v in s[4*(k==15)+j//4::8])}
 assert A=={(0,15),(15,0)} and A<=B
 assert {(j,k) for j in range(16) for k in (0,15) if j!=k}-B==({(1,0)} if i>=12 else set())
 main,_=get(0x2d0,i,64)
 for f in range(len(s)//8):
  word=struct.unpack_from('<I',main,64*f+4)[0]
  merged=(word&0x3ffffffc)|((s[8*f]>>2)&3)|(((s[8*f+4]>>2)&3)<<30)
  if i>=12:assert merged&3==0
 print(f'{th[i]}–{th[i+1]-1}',len(m)//64,len(s)//8,len(B),''.join(str(v>>6) for v in m[3::64]),''.join(str(v&3) for v in m[60::64]),sha(m))
PY
~~~
