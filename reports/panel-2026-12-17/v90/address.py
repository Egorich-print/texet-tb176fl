# Offline only: v39 pair-A, constant base fault, packed Gray4, no bus reads.
from collections import Counter
lo=0x61359000
prev=0x6139aa00
assert prev-lo==600*448
hi=prev+600*448
counts=Counter()
print('role bit base full_unknown_columns partial_columns known_columns unknown_y384_minus_y0')
for role,base in [('prev',prev),('cur',lo)]:
    for bit in range(32):
        start=base^(1<<bit)
        cols=[start+448*i for i in range(600)]
        assert cols[-1]+399 < 2**32
        known=[max(0,min(c+400,hi)-max(c,lo)) for c in cols]
        outside=known.count(0); inside=known.count(400);partial=600-outside-inside
        delta=sum(int(not lo<=c+192<hi)-int(not lo<=c<hi) for c in cols)
        assert partial<=1 and abs(delta)<=1
        if role=='prev' and bit==8:assert known[-1]==192 and delta==1
        counts['all_out' if outside==600 else 'all_in' if inside==600 else 'mixed']+=1
        print(role,bit,hex(start),outside,partial,inside,delta)
assert sum(counts.values())==64
print(counts)
