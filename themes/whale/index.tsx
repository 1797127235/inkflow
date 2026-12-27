import {theme,art,draw,rounded,tile,sticker} from "../../sdk/sdk"
import type {Frame} from "../../sdk/sdk"

// The original DeepSeek mascot is by Dejavu Moe. See manifest.json.
let previous="", lastLength=-1, lastPage=-1, lastChoice=-1
let actionAt=-1, left=false

function resting(ms:number){
  if(ms<1000)return "type-down"
  if(ms<3000)return "watch-0"
  if(ms<8000){
    // A slow tail flick, interrupted by a short blink.
    const t=(ms-3000)%2600
    if(t>=1750 && t<1880)return "blink"
    if(t>=1620 && t<2010)return "idle-low"
    return t<850 || t>2220?"idle-up":"idle-mid"
  }
  const t=(ms-8000)%5000
  if(t<1000 || t>4750)return "sleepy"
  if(t<1350 || t>4400)return "nod"
  return t>=2500 && t<3360?"yawn":"asleep"
}

function pose(s:Frame){
  // Track only timing and indices. Repaints must not postpone sleep.
  const now=Math.round(s.seconds*1000)
  if(actionAt<0 || now<actionAt)actionAt=now
  if(s.activity==="typing"){
    if(previous!=="typing" || lastLength!==s.preedit.length || now-actionAt>650){
      actionAt=now
      lastLength=s.preedit.length
      left=!left
    }
  }else if(s.activity==="selecting"){
    const choice=s.items.find(c=>c.selected)?.ordinal??-1
    if(previous!=="selecting" || lastPage!==s.page || lastChoice!==choice){
      actionAt=now
      lastPage=s.page
      lastChoice=choice
    }
  }
  previous=s.activity
  const age=now-actionAt
  if(s.activity==="selecting")return age<200?"think-0":"think-1"
  if(s.activity==="typing" && age<90)return left?"type-left":"type-right"
  return resting(age)
}

export default theme(s=>{
  const top=59
  let x=6
  const tiles=s.items.map(c=>{
    const left=x, w=Math.ceil(c.width)+22
    x+=w+1
    return tile(c,left,top+5,w,36,rounded(w,36,7),
      c.selected?"#DBEBFF":"#00000000",c.selected?"#163D95":"#172442",
      c.selected?"#205ED0":"#587DB6")
  })
  const width=Math.max(96,x+5)
  // Match the host's 64 × 64 commit overlay, 10 px from the right.
  return <box w={width} h={s.height}>
    <imeFrame frameWidth={width}/>
    {art(width,s.height,[
      draw.roundedRect([1,top+2,width-2,46],10,"#364C782C"),
      draw.roundedRect([0,top,width,46],10,"#B5C9E5"),
      draw.roundedRect([1,top+1,width-2,44],9,"#F8FBFF"),
      draw.roundedRect([width-68,top,48,2],1,"#7BAAF0")
    ])}
    {sticker(pose(s)+".png",width-74,0,64,64)}
    {tiles}
  </box>
})
