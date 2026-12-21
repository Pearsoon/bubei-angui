import { readFileSync as read,writeFileSync as write } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { renderToString } from 'vue/server-renderer'
import { h } from 'vue'
import * as lucide from '@lucide/vue'

process.chdir(fileURLToPath(new URL('.',import.meta.url)))
const ink='#16245D',blue='#405BF4',yellow='#FFCE45'
const page='M29 17H55Q58 17 60 19L81 40Q83 42 83 45V70Q83 84 69 84H29Q16 84 16 71V30Q16 17 29 17Z'
const fold='M57 17.3Q58.6 17.5 60 19L81 40Q82.45 41.5 82.7 43H66Q57 43 57 34Z'
const eyes={
  '眨眼':'M33 45v9 M56 52q6-9 13 0',
  '专注':'M33 46v10 M65 46v10',
  '答对':'M26 52q6-10 13 0 M56 52q6-10 13 0',
  '思考':'M32 48v7 M64 49v7 M28 37l7-2',
}
function draw(name,kind='icon'){
  const mini=kind==='mini'
  const eye=mini?'M32 44v8 M56 51l6-4 6 4':eyes[name]
  const mouth=name==='思考'?'M44 65h9':name==='专注'?'M42 62q6 6 13 0':'M41 63l4.5 4Q48 69 51 67L58 62'
  const face='<g fill="none" stroke="'+ink+'" stroke-linecap="round" stroke-linejoin="round"><path stroke-width="'+(mini?9:6.7)+'" d="'+eye+'"/><path d="'+mouth+'" stroke-width="'+(mini?7:5.3)+'"/></g>'
  const bare=kind==='paper'
  const bg=bare?'':'<rect width="100" height="100" rx="24" fill="'+blue+'"/>'
  return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">'+bg+'<g transform="rotate('+(mini?-6:-10)+' 50 50)"><path fill="#fff" d="'+page+'"/><path fill="'+yellow+'" d="'+fold+'"/>'+face+
    (bare?'<path fill="none" stroke="'+blue+'" stroke-width="4.5" d="'+page+'"/>':'')+'</g></svg>'
}
const marks={}
for (const m of Object.keys(eyes)) marks[m]=draw(m,'paper')
marks['标准']=draw('眨眼')
marks['小尺寸']=draw('眨眼','mini')
for (const [key,svg] of Object.entries(marks)) write('小折-'+key+'.svg',svg+'\n')
marks['初稿']=read('../小折.svg','utf8')
const icons={}
for (const n of ['House','Bookmark','LibraryBig','UserRound','ChevronLeft','ChevronRight','ArrowRight','Check','X','ShieldCheck','ListOrdered','Shuffle','CircleX','CheckCircle2','Star','RotateCcw','BookOpen','ArrowUpRight','ChevronDown','NotebookPen']) {
  icons[n]=await renderToString(h(lucide[n]))
}
const script='<script>const icons='+JSON.stringify(icons)+',marks='+JSON.stringify(marks)+';\n'+read('交互.js','utf8')+'</script>'
write('小折.html',read('模板.html','utf8').replace('<!--SCRIPT-->',script))
