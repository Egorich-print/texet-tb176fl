from pathlib import Path
from PIL import Image,ImageChops
p=Path(__file__).parent
preview=Image.new('L',(1200,800),210)
for i,key in enumerate(('home','library','settings','reader-long')):
 a,b=[Image.open(p/'ui'/f'{s}-{key}.png').convert('L') for s in ('before','after')]
 assert a.size==b.size==(600,800)
 pair=Image.new('L',(1204,800),160);pair.paste(a);pair.paste(b,(604,0));pair.save(p/f'{key}.png')
 print(key,480000-ImageChops.difference(a,b).histogram()[0]);preview.paste(b.resize((300,400)),(300*i,0));preview.paste(a.resize((300,400)),(300*i,400))
preview.save(p/'preview.png')
