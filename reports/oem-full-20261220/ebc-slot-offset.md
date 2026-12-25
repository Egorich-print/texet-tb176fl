# EBC: один и тот же слот в ядре и gralloc

ARM VA ядра минус C0408000 = смещение внутри ядра; G — файловые смещения ELF. Локальные Evidence IDs. Продолжение [EM1–3](ebc-mmap-pages.md).

**EO1.** В ioctl 7000h C05A4CF8–4D10 ядро получает дескриптор, читает физический адрес A из +4 и вычитает физическую базу B пула. C05A4D58 помещает A−B в первое слово ответа (sp+40h). Поля ответа +10h и +14h получают ctx+B4h и ctx+B0h соответственно, то есть 600 и 896. Здесь единица смещения — байт, не номер страницы.

**EO2.** G:4E74–4E84 передаёт структуру sp+ECh. После успешного возврата G:4E98–4ECC получает длину (600×896)>>1 = 268800. G:4ED0–4EDC прибавляет первое слово к виртуальной базе отображения и вызывает memcpy из временного буфера. G:4EE4–4EEC передаёт ту же структуру в 7001h. Поэтому даже при заданном окне на этом пути копируется целый слот.

**EO3.** C05A4E4C–4E5C восстанавливает B+(A−B) и вызывает ebc_find_buf_by_phy_addr. На пути найденного дескриптора +04h структуры становится режимом. При +20h=1 горизонтальные границы из +24h и +2Ch умножаются на 3. При штатном нуле они передаются без умножения. Вертикальные +28h и +30h переносятся без изменения. C05A4EB4 вызывает добавление в очередь. Не доказаны фактическое исполнение на устройстве, чтение DMA или показ. Окно и размер копирования — разные параметры.

Проверка из корня: выборка инструкций и модель четырёх полуоткрытых диапазонов относительно общей базы.

~~~bash
python3 -B - <<'PY'
import hashlib,capstone as c
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
g=open('scratch/oem-full-20261220/gralloc.rk29board.so','rb').read()
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
assert hashlib.sha256(g).hexdigest()=='523f0e89b4dc7d978b65d20cd265441783aa6a0c66f7da527d5f8c59eded2445'
for data,base,x,y in [(b,0xc0408000,0xc05a4cf8,0xc05a4d84),(g,0,0x4e74,0x4ef0),(b,0xc0408000,0xc05a4e40,0xc05a4eb8)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(data[x-base:y-base],x):
  if i.mnemonic in ('rsb','mul','muleq','asr','add','bl'):print(hex(i.address),i.mnemonic,i.op_str)
  # Для полной трассы: print(hex(i.address),i.mnemonic,i.op_str)
size=600*896//2
for j in range(4):
 off=j*size;assert off+size<=1075200;print(j,off,off+size)
PY
~~~

~~~text
0xc05a4cf8 bl #0xc05a7e1c
0xc05a4d00 bl #0xc05a79e0
0xc05a4d10 rsb r5, r0, r5
0xc05a4d34 bl #0xc07a5e1c
0xc05a4d4c bl #0xc07a5e1c
0x4e78 add r2, sp, #0xec
0x4e84 bl #0x1b5c
0x4eb0 mul r2, r2, ip
0x4ecc asr r2, r2, #1
0x4ed8 add r0, r0, lr
0x4edc bl #0x1af0
0x4ee8 add r2, sp, #0xec
0x4eec bl #0x1b5c
0xc05a4e40 bl #0xc0578528
0xc05a4e4c bl #0xc05a79e0
0xc05a4e54 add r4, r0, r4
0xc05a4e5c bl #0xc05a7a00
0xc05a4e88 muleq r3, r2, r3
0xc05a4e9c muleq r2, r2, r3
0xc05a4eb4 bl #0xc05a8178
0 0 268800
1 268800 537600
2 537600 806400
3 806400 1075200
~~~
