import unicorn as U,struct,hashlib,sys
from unicorn.arm_const import *
b=open('reports/panel-2026-12-19/v97/board/tb176fl-kernel.bin','rb').read()
assert hashlib.sha256(b).hexdigest()=='be4e655df6a65197074dfd1431ab9f2bd9fc39d73a1785870f2cc0cf4e3735a7'
B=0x60400000; S=0x61000000; C=S+0x268; E=0x10114000
u=U.Uc(U.UC_ARCH_ARM,U.UC_MODE_ARM);r=u.reg_read;w=u.reg_write
for a,n in [(B,0x400000),(S-0x10000,0x20000),(0x20000000,0x100000),(E,0x4000)]:u.mem_map(a,n)
u.mem_write(B,b)
def put(a,v):u.mem_write(a,struct.pack('<I',v))
def get(a):return int.from_bytes(u.mem_read(a,4),'little')
def pc():return r(UC_ARM_REG_PC)-B
w(UC_ARM_REG_SP,S+0x600);put(0x2006007c,2)
for i in range(4):w(UC_ARM_REG_R0+i,S+0x2000+i*0x1000)
def hook(u,k,a,n,v,d):
 if C+24<=a<C+32 or C+64<=a<C+80 or E<=a<E+0x1000: print(hex(pc()),hex(a),hex(v))
u.hook_add(U.UC_HOOK_MEM_WRITE,hook)
u.hook_add(U.UC_HOOK_MEM_INVALID,lambda u,k,a,n,v,d: print('bad',hex(pc()),hex(a)))
def run(i,j):
 u.emu_start(B+i,B+j,count=200000);print('stop',hex(pc()),hex(r(UC_ARM_REG_SP)),hex(r(UC_ARM_REG_R3)));assert pc()==j
run(0x192b8,0x1967c)
run(0x196dc,0x19a2c)
run(0x19be4,0xd2b4)
ctx=r(UC_ARM_REG_R3)
assert ctx==C and get(C+24)==E and get(C+28)==0x4000
print(sys.version.split()[0],U.__version__,len(b))
# Disjoint consumer replay. Only synthetic plan/flags, never seed the base.
put(C+68,800);put(C+72,600);put(C+160,1)
trace=[]
def store(u,k,a,n,v,d):
    if pc()==0x78284:
        assert n==4 and E<=a<E+0x4000
        trace.append(a-E)
u.hook_add(U.UC_HOOK_MEM_WRITE,store)
snapshot=u.context_save()
stack=bytes(u.mem_read(S-0x10000,0x20000))
for reuse in (0,1):
    u.context_restore(snapshot)
    u.mem_write(S-0x10000,stack)
    u.mem_write(E,bytes(0x4000))
    trace.clear();put(E+44,0xdeadbeef)
    w(UC_ARM_REG_LR,B+0x100)
    for i,x in enumerate((S+0x6000,ctx,0xd8030000,reuse)):w(UC_ARM_REG_R0+i,x)
    run(0xce54,0x100)
    print('reuse',reuse,'offsets',list(map(hex,trace)))
    assert get(E+44)==(0xdeadbeef if reuse else 0x2580320)
    assert trace.count(44)==1-reuse and get(S+0x6000)==0xffffffff
    assert trace[-3:]==[80,8,80]
print('PASS')
