# Режим 11: зависимость кода от позиции в группе

**P11.1.** OEM IMG +0x67E40, ARM VA C05A200C–212C, SHA участка проверяется ниже. [DM3](ebc-direct-mode.md): при равных 16-битных группах C05A2034–203C дают нулевой байт. Иначе сравнение первой тетрады S=T, трёх остальных S=2T (2074, 2094, 20B4). Позиции 0…3 от младшей тетрады. В режиме 11 [таблица 2D0](ebc-lut-families.md) отличается от 3D0 режима 12. При изменении к T=1…7 [check_part_mode](ebc-part-mode.md) не переводит кадр в режим 6.

**P11.2.** В группе из четырёх одинаковых переходов 2T→T для T=1…7 только позиция 0 получает пару из LUT, остальные три получают ноль. Других изменившихся пар с S=2T нет. Для неизменного S=T≠0 в позициях 1…3 при отличии соседа, наоборот, выбирается диагональная пара LUT. В таблице — диапазон °C, всего фаз, затем число фаз с ненулевой первой парой для 2→1, 4→2, …, 14→7. Последнее число — фазы с ненулевыми кодами у трёх неизменных соседей в примере 0x2222→0x2221. При полностью равных группах выход нулевой независимо от диагонали.

~~~text
0–2 119 101 112 113 104 104 112 114 112
3–5 85 78 77 75 79 74 75 79 74
6–8 76 69 68 68 64 69 70 66 68
9–11 76 69 69 67 71 67 68 67 68
12–14 68 61 60 62 60 63 61 60 60
15–17 62 51 52 51 50 55 50 54 50
18–20 57 49 48 51 45 46 49 49 50
21–23 54 49 46 43 45 47 51 42 46
24–26 51 47 43 40 42 45 43 44 44
27–29 51 44 42 41 42 45 41 42 40
30–32 59 54 51 49 50 55 53 54 52
33–37 68 56 60 61 59 61 59 66 58
38–42 68 57 60 62 61 61 61 60 58
43–49 68 57 58 60 60 61 61 61 56
~~~

**P11.3.** Расчёт на отдельном архиве платы для объявленных фаз, без исполнения ядра. Не доказывает выбор режима 11 в приложении, физическую полярность, видимость периодического рисунка или причину полос. Модель из корня проекта:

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
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40+0x19a00c);assert sha(f.read(0x124))=='89a80f51baf438113bd20b6a038bed189d76ee77ce2b56ca4fed1efaf561bb6b'
def pack(s,t,W):
 if s==t:return 0
 out=0
 for j in range(4):
  a=(s>>(4*j))&15;b=((t<<1)>>(4*j))&30
  if a!=(b if j else b//2):out|=((W[a]>>b)&3)<<(2*j)
 return out
th=list(r[0xd0:0xde])+[50]
for i in range(14):
 m,_=get(0x2d0,i,64);n=len(m)//64;counts=[0]*7;neighbor=0
 for W in struct.iter_unpack('<16I',m):
  for k in range(1,8):
   code=(W[2*k]>>(2*k))&3
   assert pack(0x2222*k,0x1111*k,W)==code
   counts[k-1]+=bool(code)
  assert pack(0x2222,0x2222,W)==0
  x=pack(0x2222,0x2221,W);assert x>>2==((W[2]>>4)&3)*21
  neighbor+=bool(x>>2)
 assert min(counts)>0
 print(f'{th[i]}–{th[i+1]-1}',n,*counts,neighbor)
PY
~~~
