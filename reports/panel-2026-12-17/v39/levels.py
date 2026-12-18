from pathlib import Path
from statistics import mean
import sys
root=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(root/'v26'))
from cut import profile,load
for v in (34,36,37,38,39):
 for name in ('retained','late'):
  path=f'v{v}/live/{name}.png'
  if not (root/path).is_file(): continue
  x=load(path)
  def levels(y):
   z=profile(x,y)
   return [round(mean(z[j:k]),1) for j,k in [(40,118),(158,233),(273,349),(389,464),(504,560)]]
  print(v,name,levels(300),levels(360),round(mean(profile(x,324)[30:570]),1))
