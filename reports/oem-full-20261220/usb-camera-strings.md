# TB-176FL v1.0 — где встречается camera в ядре

**USBC1.** Все 8 совпадений ASCII без учёта регистра из [PCAM4](pretest-pmem.md) входят в названия продуктов таблицы USB Mass Storage. Обратный поиск проверяет все поля +4, а не только первую ссылку на строку. Это сведения о периферии, которую различает драйвер накопителей, а не свидетельство регистрации видеозахвата или подключения устройства к книге.

**USBC2.** VA ядра, база C0408000h. storage_probe C066AE5C сохраняет аргумент r1 в r4. На пути к usb_stor_probe1 (BL на C066AEA0) берёт разность с D=C090E990, совпадающим с экспортом usb_storage_usb_ids. Сдвиг на 2 и умножение на CCCCCCCDh для смещения 20n дают n в младших 32 битах. Аргумент r3 = C090D754h + 16n. Проверка ниже идёт обратно от строки к записи, затем вперёд от USB ID; в каждом случае выставлены оба бита сопоставления производителя и продукта. Не проверялись оставшиеся условия выбора, успешность probe и наличие аппаратной камеры.

После инструкций: K совпадения, VA записи названия, индекс n, VA записи USB, VID:PID, производитель и продукт. SHA ядра проверяется перед анализом. Команда из корня проекта.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
import re
D=lit(0xc066ae78);M=lit(0xc066ae8c);T=lit(0xc066ae98)
assert D==u(0xc08a92a8) and sy[0xc08a92a8]=='__ksymtab_usb_storage_usb_ids'
assert (D,M,T)==(0xc090e990,0xcccccccd,0xc090d754)
for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x262e78:0x262ea4],0xc066ae78):print(hex(i.address),i.mnemonic,i.op_str)
s=lambda x:b[x-v:b.index(bytes(1),x-v)].decode('ascii')
hits=list(re.finditer(b'camera',b,re.I));assert len(hits)==8
for m in hits:
 k=m.start();j=b.rfind(bytes(1),0,k)+1;rows=[x for x in range(T,D-15,16) if u(x+4)==v+j];assert rows
 for row in rows:
  n=(row-T)//16;addr=D+20*n;assert ((((addr-D)>>2)*M)&0xffffffff)==n
  flags,vid,pid=struct.unpack_from('<HHH',b,addr-v);assert flags&3==3
  print('%06X %08X %3d %08X %04X:%04X'%(k,row,n,addr,vid,pid),s(u(row)),s(u(row+4)))
PY
~~~

~~~text
0xc066ae78 ldr r3, [pc, #0x38]
0xc066ae7c mov r2, r4
0xc066ae80 mov r1, r5
0xc066ae84 add r0, sp, #4
0xc066ae88 rsb r4, r3, r4
0xc066ae8c ldr r3, [pc, #0x28]
0xc066ae90 asr r4, r4, #2
0xc066ae94 mul r4, r3, r4
0xc066ae98 ldr r3, [pc, #0x20]
0xc066ae9c add r3, r3, r4, lsl #4
0xc066aea0 bl #0xc066a894
47D6BE C090D8C4  23 C090EB5C 0436:0005 Microtech CameraMate
47D6BE C090DEC4 119 C090F2DC 07AF:0006 Microtech CameraMate
47D7AF C090D974  34 C090EC38 04A5:3010 Tekom Technologies, Inc 300_CAMERA
47D7AF C090DB34  62 C090EE68 052B:1801 Tekom Technologies, Inc 300_CAMERA
47D7AF C090DB44  63 C090EE7C 052B:1804 Tekom Technologies, Inc 300_CAMERA
47D7AF C090DB54  64 C090EE90 052B:1807 Tekom Technologies, Inc 300_CAMERA
47D837 C090D9E4  41 C090ECC4 04DA:0901 Panasonic LS-120 Camera
47D862 C090DA04  43 C090ECEC 04DA:2372 Panasonic DMC-LCx Camera
47D875 C090DA14  44 C090ED00 04DA:2373 LEICA D-LUX Camera
47D999 C090DB64  65 C090EEA4 052B:1905 Tekom Technologies, Inc 400_CAMERA
47D999 C090DB74  66 C090EEB8 052B:1911 Tekom Technologies, Inc 400_CAMERA
47DAD5 C090DC94  84 C090F020 0595:4343 Fujifilm Digital Camera EX-20 DSC
47DD73 C090DEF4 122 C090F318 07CF:1001 Casio QV DigitalCamera
~~~
