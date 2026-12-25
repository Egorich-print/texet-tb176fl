# Режим 0: фактические отличия LUT на архиве платы

**LD1.** Воспроизведение [цикла LM1](ebc-lut-merge.md) из OEM (ARM VA C05A0CF8–C05A0D44), а не измерение панели. Ядро из IMG +0x67E40, SHA-256 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c. RKF — отдельная архивная копия платы, не извлечение из IMG. Температура расчётная. Показаны отличия относительно основной распакованной таблицы, не число операций записи. Остаток — число бит от конца последнего нужного кода до следующей записи (основная/дополнительная).

| °C | Основных фаз | Доп. фаз | Δ фаз | Δ слов LE32 | Δ байтов | Δ бит | Остаток |
|---|---:|---:|---:|---:|---:|---:|---:|
| 0–2 | 119 | 49 | 49 | 780 | 1340 | 2095 | 3/8 |
| 3–5 | 85 | 42 | 42 | 650 | 1114 | 1574 | 24/6 |
| 6–8 | 76 | 38 | 38 | 592 | 1011 | 1398 | 1/15 |
| 9–11 | 76 | 38 | 38 | 592 | 980 | 1308 | 15/1 |
| 12–14 | 68 | 29 | 29 | 449 | 720 | 1040 | 11/25 |
| 15–17 | 62 | 25 | 25 | 390 | 592 | 819 | 4/18 |
| 18–20 | 57 | 22 | 22 | 339 | 537 | 808 | 11/31 |
| 21–23 | 54 | 22 | 22 | 334 | 532 | 754 | 28/32 |
| 24–26 | 51 | 22 | 22 | 317 | 512 | 718 | 9/11 |
| 27–29 | 51 | 18 | 18 | 264 | 444 | 639 | 28/32 |
| 30–32 | 59 | 17 | 17 | 271 | 463 | 721 | 22/11 |
| 33–37 | 68 | 15 | 15 | 232 | 308 | 409 | 30/27 |
| 38–42 | 68 | 15 | 15 | 232 | 321 | 420 | 12/31 |
| 43–49 | 68 | 15 | 15 | 232 | 329 | 422 | 10/15 |

**LD2.** SHA-256 всей основной LUT до и после (включая неизменяемый хвост):

~~~text
0–2 394409b497272d7c096081cfef3be28178aecad4c43d4817c2ad15393122a68c b1e97f1905a25828cece4fa8d724b1fe7a5a2c100a74aa36b053456d160ed53a
3–5 f47e2ac6715fff50b7da6ee366b8416b4b3e0f28e3b884a096234366f672179c 599a5385cd8c21c7f9bc03abcb253986aec678257e50e578d37defbcf2e994e0
6–8 d70d1034f3f71977fcc7e7a1d740fb816483c27d0932b9991c6801c71dc21f0b bf093d0f232cd8fce4e7ed2b2b959c059ba661ecb5d1c78bfa4d3ed29a647fa6
9–11 a638eb973bfc29913e879160ac5678d0ee796f9b1026619b2feeefa7761369a3 d960ec63bd3c3b70fecafde18c8c84240390101b786823b8878b9fe9130a6664
12–14 f6a00426dd928250119ce37fc72d3350b43c54f1e72f14909916132297e69d41 fc791cb11e03ffbfd76ef1905fe515c4b62009f0404bbff0e2af776618d3a870
15–17 323d35dc8a7811544ccaa69e4d2bd2626d514a9cd6f3981341af47b468999d7e a8f0fd7ad1275f8cc279b40138a87dabd42f4acb45457afe83c9a1c49c42795d
18–20 d191a87edfd7bce11042cf8cd0fe91261d8faf33af248054f78e1b370075fbab 6d02bdaf8087b852cb4766bfdccc952e0af3281ea91030a5b125b04d295e8d3d
21–23 61a74fc7dfdd317ee7d3f56dd8ece1fea4774d762dbb8fc27cbfe2419a86a2cc 56a9add660ca16e8c74c99223ca3a12844f567f04c68727b4083dddc0f2ef0ea
24–26 4465d91fe71ecfdafb1f9f5bd5930d73220844871937503170a70002f6a78b05 896f24b98ea8c95d0afeb2646ba62912185c70885231d93e59828e51808523c7
27–29 367fcb27627d6ce409239d078c208da6b69d5ebf7e34dd18b8245c416892b71a d9b03edef41d27228ac32fa36d95f58f30a91acbb9e879231ff3d73a72ef3b93
30–32 13ca4b357d3c3fcdfb44f8002f48329369e48f52d459e9ab4a59fffe4e09144d cf429ff573b5e57ae22742ba0c732075542abc1ae7faf4e9106aaed53f24dc63
33–37 b10b2cabebfda8681fc835fc981fe32ca03d2fce3244ea315ce399b4df7aa94a 9845d9ec2443b91c9c9c9a56e4a403bf216e0ec1bf0f793973509e2375823b80
38–42 68664191ac55a872269c38e5c5f55ac449298adaaf7ba96b63dff8467c9de72b a5354cc0f6fcdc1cc553a183f5e4cd1c828b20139015ffaa9165f42cb6b8534b
43–49 74fc6e2d2491ac4908bbb8de5cc1b0541a5332c3641cffc9b21d30bc6c4ffee5 cb0e72852f6e48c824168ea4302f247e78949d1edadeef68f23d9dccaf01a494
~~~

**LD3.** Проверка из корня проекта. Для весов этого архива очередь по (вес, индекс) даёт те же дочерние узлы во всех 255 развилках, что и строгие сравнения zip_init (C05A19F8). zip_decode (C05A1B8C) идёт от узла 510 старшим битом вперёд. Для 28 потоков проверяется обратное кодирование всех потреблённых битов. Первичная проверка равенства целых записей с zip_encode не прошла; причина — дополнение. Во всех 28 записях после полезных битов следуют 1–32 нулевых бита до строго следующей границы 32 бит. При 22 °C это 28 и 32 бита. Из 352 обработанных слов изменились 334, из 1408 байтов — 532; оставшиеся 2048 байтов основной LUT не затронуты. Физическое назначение битов и выбор файла при работе устройства этим не устанавливаются.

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
 d=bytes(x^y for x,y in zip(m,out));assert not any(d[len(s)*8:])
 assert all(not(v&0x3ffffffc) for v, in struct.iter_unpack('<I',d))
 count=lambda n:sum(any(d[k:k+n]) for k in range(0,len(d),n))
 print(f'{th[i]}–{th[i+1]-1}',len(m)//64,len(s)//8,count(64),count(4),count(1),sum(bin(x).count('1') for x in d),f'{l}/{k}',sha(m),sha(out))
PY
~~~
