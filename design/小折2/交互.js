const qs=selector=>document.querySelector(selector)
const art=(name,width='')=>'<img alt="'+name+'" '+(width?'width="'+width+'"':'')+' src="data:image/svg+xml;charset=utf-8,'+encodeURIComponent(marks[name])+'">'
const {House,Bookmark,LibraryBig,UserRound,ChevronLeft,ChevronDown,ArrowRight,Check,X,ShieldCheck,ListOrdered,Shuffle,CircleX}=icons
const scenes=['首页','答题','答对','答错','完成']
const faces=['眨眼','专注','答对','思考']
marks['探头']=marks['眨眼'].replace(/<path d="M41 63[^>]*\/>/,'')
const questions=[
 ['安全标志中，表示禁止、停止含义的安全色是哪一种？',['蓝色','红色','黄色','绿色'],1,'红色表示禁止、停止。黄色表示警告，蓝色表示指令，绿色表示安全提示。'],
 ['设备已经停止运转，就可以认定所有电源均已断开。',['正确','错误'],1,'设备停转不能证明所有电源已经断开，仍可能存在其他供电来源。'],
 ['安全标志中，蓝色通常表示哪一类信息？',['指令','禁止','警告','安全提示'],0,'蓝色表示必须遵守的规定，例如必须戴安全帽。']
]
let current=0, saved=new Set(), wrong=new Set(), results=[], order=[0,1,2], view=0
const active=()=> order[current]
const counter=()=>36+results.length
const title=()=>'<header class="mast"><b>'+art('标准')+'不背安规</b><small>'+ShieldCheck+'本地离线</small></header>'
const tabs=selected=>'<div class="tabs">'+['练习','题库','我的'].map((x,i)=>'<button class="'+(i===selected?'active':'')+'" data-to="'+[0,5,6][i]+'">'+[House,LibraryBig,UserRound][i]+x+'</button>').join('')+'</div>'
const primary=(name,to,disabled=false)=>'<button class="primary" data-to="'+to+'" '+(disabled?'disabled':'')+'>'+name+ArrowRight+'</button>'
const numbers=(a,b,c)=>'<div class="daily"><div><b>'+a+'</b>答题数</div><div><b>'+b+'</b>答对数</div><div><b>'+c+'%</b>正确率</div></div>'
function home(){
  let n=counter(),today=12+results.length,right=10+results.filter(Boolean).length
  return title()+'<section><button class="bankname" data-to="5">电力安全基础'+ChevronDown+'</button>'+
    '<div class="dial">'+art('探头')+'<div class="ring" style="--arc:'+n*7.2+'deg"><div class="inside"><b>'+n*2+'<small>%</small></b><span>已练 '+n+' / 50 题</span></div></div></div>'+
    primary('继续练习',1)+'<div class="modes">'+['顺序练习','随机练习','错题本','收藏夹'].map((label,i)=>'<button data-mode="'+i+'">'+[ListOrdered,Shuffle,CircleX,Bookmark][i]+label+'</button>').join('')+'</div>'+
    '<div class="brief">今日学习</div>'+numbers(today,right,Math.round(right/today*100))+'</section>'+tabs(0)
}
function quiz(choice){
  const [stem,options,correct,note]=questions[active()]
  const answered=choice!==undefined
  const buttons=options.map((text,k)=>{
    const state=!answered?'':k===correct?'good':k===choice?'bad':''
    return '<button class="opt '+state+'" data-choice="'+k+'" '+(answered?'disabled':'')+'><b>'+String.fromCharCode(65+k)+'</b>'+text+(state==='good'?Check:state==='bad'?X:'')+'</button>'
  }).join('')
  const right=choice===correct
  const feedback=answered?'<div class="feedback">'+art(right?'答对':'思考')+(right?'回答正确':'正确答案：'+String.fromCharCode(65+correct))+'</div><p class="note">'+note+'</p>':''
  return '<header class="qbar"><button aria-label="返回" data-to="0">'+ChevronLeft+'</button>顺序练习<button aria-label="收藏题目" aria-pressed="'+saved.has(active())+'" class="'+(saved.has(active())?'saved':'')+'" data-save>'+Bookmark+'</button></header>'+
    '<section class="quiz"><div class="kind"><em>'+(options.length===2?'判断题':'单选题')+'</em>'+(current+37)+' / 50</div>'+
    '<div class="track"><div style="width:'+(current+37)*2+'%"></div></div><h2>'+stem+'</h2>'+buttons+feedback+
    primary(current===order.length-1?'完成练习':'下一题','next',!answered)+'</section>'
}
function info(scene){
  const done=scene===4,library=scene===5,profile=scene===6
  const headline=['本组完成','电力安全基础','我的学习','错题本','收藏夹'][scene-4]
  const label=['本次练习','当前题库 · 共 50 题','学习记录仅保存在本机','本次体验中答错的题目','本次体验中收藏的题目'][scene-4]
  let content=''
  if(done){
    const total=results.length||3,correct=results.length?results.filter(Boolean).length:3
    content=numbers(total,correct,Math.round(correct/total*100))
  }else if(library||profile){
    content='<button class="listrow" data-to="7">错题本<span>'+wrong.size+' 题</span></button><button class="listrow" data-to="8">收藏夹<span>'+saved.size+' 题</span></button>'
  }else{
    const ids=scene===7?wrong:saved
    content=ids.size?[...ids].map(id=>'<button class="listrow" data-id="'+id+'">'+questions[id][0]+'</button>').join(''):'<p>暂时没有题目</p>'
  }
  return title()+'<section class="details"><div class="medal">'+art(done?'答对':library?'专注':'眨眼')+'</div><h2>'+headline+'</h2><p class="sub">'+label+'</p>'+content+primary(library?'开始练习':'返回首页',library?1:0)+'</section>'+tabs(library?1:profile?2:0)
}
function expression(index){
  const name=faces[index]
  const svg=marks['标准'].replace(/<g transform=.*<\/g>/,marks[name].match(/<g transform=.*<\/g>/)[0].replace(/<path fill="none" stroke="#405bf4"[^>]+\/>/i,''))
  marks['预览']=svg
  qs('#big').innerHTML=art('预览')
  document.querySelectorAll('.faces button').forEach((el,i)=>el.classList.toggle('active',i===index))
}
function show(scene,choice){
  view=scene
  const [,,correct]=questions[active()]
  if(choice===undefined&&scene===2) choice=correct
  if(choice===undefined&&scene===3) choice=correct===0?1:0
  qs('.preview').innerHTML='<div class="phone">'+(scene===0?home():scene<=3?quiz(choice):info(scene))+'</div>'
  document.querySelectorAll('.switch button').forEach((el,i)=>el.classList.toggle('active',i===scene))
  expression([0,1,2,3,2][scene]??0)
}
function restart(ids=[0,1,2]){order=ids;current=0;results=[]}
function init(){
  qs('.switch').innerHTML=scenes.map((t,i)=>'<button data-scene="'+i+'">'+t+'</button>').join('')
  qs('.faces').innerHTML=faces.map((t,i)=>'<button data-face="'+i+'">'+art(t)+t+'</button>').join('')
  qs('.sizes').innerHTML='<div class="pair"><div>'+art('初稿',64)+'<small>初稿</small></div>'+ArrowRight+'<div>'+art('标准',64)+'<small>新版</small></div></div>'+
    [48,32,24,16].map(n=>'<div><span>'+art(n<32?'小尺寸':'标准',n)+'</span>'+n+' px</div>').join('')
  show(0)
}
document.addEventListener('click',event=>{
  const button=event.target.closest('button')
  if(!button||button.disabled)return
  const data=button.dataset
  if('face' in data)return expression(+data.face)
  if('scene' in data){
    restart()
    show(+data.scene)
    if(innerWidth<=814)qs('.preview').scrollIntoView()
  }else if('choice' in data){
    const correct=+data.choice===questions[active()][2]
    results[current]=correct
    if(correct)wrong.delete(active());else wrong.add(active())
    show(correct?2:3,+data.choice)
  }else if('save' in data){
    if(saved.has(active()))saved.delete(active());else saved.add(active())
    button.classList.toggle('saved',saved.has(active()))
    button.setAttribute('aria-pressed',saved.has(active()))
  }else if('mode' in data){
    if(+data.mode>1)return show(+data.mode+5)
    restart(+data.mode===1?[2,0,1]:undefined)
    show(1)
  }else if('id' in data){
    restart([+data.id]); show(1)
  }else if(data.to==='next'){
    if(current+1>=order.length)return show(4)
    current++; show(1)
  }else if('to' in data){
    if(+data.to===1&&results.length>=order.length)restart()
    show(+data.to)
  }
})
init()
