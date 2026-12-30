// 日本語の語から、公開の検索へ渡す英語の語を引く表を作る。
// 元の表: JMdict(EDRDG)、https://github.com/scriptin/jmdict-simplified の jmdict-eng-common(CC BY-SA 4.0)
// 使い方: node tools/words/make-words.mjs <jmdict-eng-common-*.json> crates/theocore/src/references/words.tsv
// 一行に「見出し <タブ> 英語|英語」。同じ見出しの語が複数ある時だけ、英語を三つまで並べる。
import fs from "node:fs";
const d=JSON.parse(fs.readFileSync(process.argv[2]));
const out=new Map(), rank=new Map();
for(const w of d.words){
  const s=w.sense.filter(s=>s.partOfSpeech.some(p=>/^(n|adj|v|vs|adv)/.test(p))&&!/^(pn|prt|conj|aux)/.test(s.partOfSpeech[0]));
  if(!s.length) continue;
  const g=[];
  for(const x of s.slice(0,1)){ const t=x.gloss.find(g=>g.type==null)?.text; if(t){const c=t.replace(/\s*\([^)]*\)/g,"").replace(/^(to|a|an|the) /,"").trim(); if(c&&c.split(" ").length<=3&&!g.includes(c))g.push(c);} if(g.length==2)break;}
  if(!g.length) continue;
  const heads=[...w.kanji.filter(k=>k.common).map(k=>k.text), ...w.kana.filter(k=>k.common&&(/^[ァ-ヶー]+$/.test(k.text)||!w.kanji.length)).map(k=>k.text)];
  for(const h of heads){ const o=out.get(h)??[]; for(const x of g) if(!o.includes(x)&&o.length<3)o.push(x); out.set(h,o); }
}
const rows=[...out].sort((a,b)=>a[0]<b[0]?-1:1).map(([h,g])=>h+"\t"+g.join("|"));
fs.writeFileSync(process.argv[3],rows.join("\n")+"\n");
console.log(rows.length,d.version,d.dictDate);
