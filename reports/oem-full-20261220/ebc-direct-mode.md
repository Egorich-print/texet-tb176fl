# Режим 12: программный выбор кода, не пороговая обработка

**DM1.** OEM IMG +0x67E40, SHA-256 ядра 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c. Короткие ARM VA с префиксом C05A. LE32 по 27DC, 3370, 3808 плюс 4×режим: для 12 соответственно 295C, 367C, 3858; для 2 — 2A6C, 37D4, 38A0. [Общая таблица](ebc-two-level.md) не означает одинаковый путь. 11 разделяет диспетчеры с 12, но не обязательно LUT.

**DM2.** 2970–2988: +8 получает n из байта +4. EBC+24 получает преобразованный адрес A, +28 ноль. 29C0 вызов для A, затем +8 уменьшается и 29E8 вызов для B. Текущий дескриптор +174 даёт r1, предыдущий +170 даёт r2 (смещения относительно ctx). В 3858–3880 ненулевой остаток уменьшается с пробуждением процесса; ноль при входе ведёт на 3884. В рабочем потоке повторный вызов на 37D0. Это не измерение числа IRQ.

**DM3.** direct_mode_data_change [200C,2130), SHA-256 89a80f51baf438113bd20b6a038bed189d76ee77ce2b56ca4fed1efaf561bb6b. Фаза = байт +4 минус слово +8. Для [штатной геометрии](ebc-auto-geometry.md) 600 строк по 896/4=224 выходных байта. Равные входные полуслова дают ноль. Иначе для каждой тетрады S предыдущего и T текущего изображения берётся пара 2T из слова S в фазе. При S=T в первой позиции или S=2T в остальных выбирается ноль (2040–2060, 2074, 2094, 20B4). Для архива 3D0 это не меняет ни одной пары: ненулевыми могут быть только 0→15 и 15→0. Промежуточный уровень на любой стороне не округляется к 0 или 15 внутри этой функции. Возможную обработку до неё и физический эффект нулевого кода это не устанавливает.

**DM4.** 189440 сравнений модели по четырём позициям, всем парам и фазам 14 диапазонов. Только объявленные фазы, без допущений о синхронизации:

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
checks=0
for i in range(14):
 m,_=get(0x3d0,i,64)
 for f in range(len(m)//64):
  words=struct.unpack_from('<16I',m,64*f)
  for j in range(4):
   for old in range(16):
    for new in range(16):
     code=(words[old]>>(2*new))&3
     actual=0 if old==(2*new if j else new) else code
     assert actual==code
     assert not code or (old,new) in [(0,15),(15,0)]
     checks+=1
print(checks)
PY
~~~
