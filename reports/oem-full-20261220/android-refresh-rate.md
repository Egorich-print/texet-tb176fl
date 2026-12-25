# Что означает частота обновления Android в OEM

**FR1.** В [профиле framebuffer](fb-screen-profile.md) S+0C содержит 65000000. Для F=[ctx+4] в rk29fb_probe C0416524–6588 (VA ядра, база C0408000) оно копируется без преобразования в F+84h, то есть var.pixclock (+64h). В поля +68,+6C,+70,+74 структуры var идут соответственно 100,210,10,18. Длительности синхроимпульсов +78,+7C отдельны. ID локальные.

**FR2.** В gralloc.rk29board.so (далее VA ELF) после второго ioctl 4600h в 5620 база var=sp+50h. Участок 562C–5690 вычисляет H=xres+left+right, V=yres+upper+lower, без hsync_len и vsync_len. Для обычных положительных входов без переполнения q=floor(10¹⁵/(H×V×pixclock)). При нулевом младшем слове частного подставляется 60000. Затем это слово как знаковое целое переводится в float32 и делится на 1000. Нулевой знаменатель здесь не моделируется.

**FR3.** Если второй ioctl вернёт исходные поля FR1, H=1110, V=628, q=22, поэтому получится **0,022 Гц**, а не 60. Число 65000000 используется как частота в load_screen, но здесь попадает в знаменатель как период в пикосекундах. Синтетический контроль 1540000000 даёт q=0 и 60 Гц. Это не показания устройства: между probe и вторым чтением есть другие операции, включая ioctl в 55F0, сохранение исходных полей не установлено.

**FR4.** 57F0 → модуль+1BC, 5D50/5D70 → framebuffer_device_t+60. В libsurfaceflinger.so 1D4D2/1D4DC/1D4E0 это слово через указатель окна +70 передаётся в DisplayHardware+24 и далее в [mRefreshRate](surface-display-record.md). Формула не измеряет время исполнения LUT, IRQ или смены страницы на стекле. Нельзя выводить период физического обновления панели из этого значения.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
assert lit(0xc059af34)==65000000
for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0xe524:0xe58c],0xc0416524):print(hex(i.address),i.mnemonic,i.op_str)
import struct,hashlib,capstone as c
b=open('scratch/oem-full-20261220/gralloc.rk29board.so','rb').read()
assert hashlib.sha256(b).hexdigest()=='523f0e89b4dc7d978b65d20cd265441783aa6a0c66f7da527d5f8c59eded2445'
u=lambda p:struct.unpack_from('<I',b,p)[0]
z=lambda p:b[p:b.index(bytes(1),p)]
S=[struct.unpack_from('<10I',b,u(32)+40*i) for i in range(struct.unpack_from('<H',b,48)[0])]
rel={}
for s in S:
 if s[1]!=9:continue
 sym=S[s[6]];st=S[sym[6]][4]
 for k in range(s[4],s[4]+s[5],8):rel[u(k)]=z(st+u(sym[4]+16*(u(k+4)>>8)))
x=0x1c64;assert rel[x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)]==b'__aeabi_uldivmod'
for x,y in [(0x5618,0x5694),(0x56d8,0x56dc),(0x573c,0x5740),(0x5760,0x5764),(0x57f0,0x57f4),(0x5d50,0x5d54),(0x5d70,0x5d74)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x:y],x):print(hex(i.address),i.mnemonic,i.op_str)
assert 0x38d7ea4c68000==10**15 and u(0x5a90)==0x447a0000
H=800+100+210;V=600+10+18
for P in [65000000,1540000000]:
 q=10**15//(H*V*P);print(H,V,P,q,(q or 60000)/1000)
import struct,hashlib,capstone as c
b=open('scratch/oem-full-20261220/libsurfaceflinger.so','rb').read()
assert hashlib.sha256(b).hexdigest()=='9df604ba79ee7f64630ac54cf851209a2f18f87396e61b5a6dd41e1e4aacf01b'
for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[0x1d4cc:0x1d4e2],0x1d4cc):print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
0xc0416524 ldr ip, [r4, #0x2c0]
0xc0416528 str ip, [r3, #0x84]
0xc041652c mov r3, #0x2c4
0xc0416530 ldrh ip, [r4, r3]
0xc0416534 ldr r3, [r4, #4]
0xc0416538 str ip, [r3, #0x88]
0xc041653c movw r3, #0x2c6
0xc0416540 ldrh ip, [r4, r3]
0xc0416544 ldr r3, [r4, #4]
0xc0416548 str ip, [r3, #0x8c]
0xc041654c movw r3, #0x2ca
0xc0416550 ldrh ip, [r4, r3]
0xc0416554 ldr r3, [r4, #4]
0xc0416558 str ip, [r3, #0x90]
0xc041655c mov r3, #0x2cc
0xc0416560 ldrh ip, [r4, r3]
0xc0416564 ldr r3, [r4, #4]
0xc0416568 str ip, [r3, #0x94]
0xc041656c movw r3, #0x2ce
0xc0416570 ldrh ip, [r4, r3]
0xc0416574 ldr r3, [r4, #4]
0xc0416578 str ip, [r3, #0x9c]
0xc041657c mov r3, #0x2c8
0xc0416580 ldrh ip, [r4, r3]
0xc0416584 ldr r3, [r4, #4]
0xc0416588 str ip, [r3, #0x98]
0x5618 mov r1, #0x4600
0x561c add r2, sp, #0x50
0x5620 bl #0x1b5c
0x5624 cmn r0, #1
0x5628 beq #0x59d4
0x562c ldr r1, [sp, #0x54]
0x5630 mov r0, #0x8000
0x5634 ldr r3, [sp, #0xc0]
0x5638 movt r0, #0xa4c6
0x563c ldr r2, [sp, #0xc4]
0x5640 str r1, [sp, #0x34]
0x5644 add r2, r2, r3
0x5648 ldr r1, [sp, #0xbc]
0x564c ldr r3, [sp, #0xb8]
0x5650 ldr r8, [sp, #0x34]
0x5654 ldr sl, [sp, #0x50]
0x5658 add r3, r1, r3
0x565c add r2, r2, r8
0x5660 ldr ip, [sp, #0xb4]
0x5664 add r3, r3, sl
0x5668 movw r1, #0x8d7e
0x566c movt r1, #3
0x5670 umull r8, sb, r2, r3
0x5674 umull r2, r3, r8, ip
0x5678 strd r8, sb, [sp, #0x40]
0x567c mla r3, ip, sb, r3
0x5680 bl #0x1c64
0x5684 ldr lr, [sp, #0xac]
0x5688 movw r3, #0xea60
0x568c cmp r0, #0
0x5690 moveq r0, r3
0x56d8 vldr s16, [sp, #0x4c]
0x573c vcvt.f32.s32 s9, s16
0x5760 vdiv.f32 s18, s9, s13
0x57f0 vstr s18, [r6, #0x1bc]
0x5d50 ldr r1, [r6, #0x1bc]
0x5d70 str r1, [r4, #0x60]
1110 628 65000000 22 0.022
1110 628 1540000000 0 60.0
0x1d4cc ldr r7, [r4, #0x48]
0x1d4ce movs r3, #0
0x1d4d0 ldr r2, [r7, #0x2c]
0x1d4d2 ldr r6, [r7, #0x70]
0x1d4d4 str r2, [r4, #0x1c]
0x1d4d6 ldr r1, [r7, #0x30]
0x1d4d8 str r1, [r4, #0x20]
0x1d4da add r1, sp, #0x5c
0x1d4dc ldr r0, [r6, #0x60]
0x1d4de str r3, [r4, #0x4c]
0x1d4e0 str r0, [r4, #0x24]
~~~
