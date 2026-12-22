import re,pathlib
p=pathlib.Path("source")
words=set()
for row in (p/'story.tsv').read_text().splitlines():words.update(row.split('\t')[2:])
for s in re.findall(r'"([^"\n]*)"',(p/'film.rs').read_text()):
 if '{' not in s and s:words.add(s)
(p/'words.txt').write_text('\n'.join(sorted(words))+'\n')
