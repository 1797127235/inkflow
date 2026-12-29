import {close} from "@inkflow"
import {measureText} from "@ime/metrics"
import {theme, ime, draw, path} from "../../sdk/sdk"
import type {DrawOp, Point, Ink} from "../../sdk/sdk"

const tau = 2*Math.PI
const clamp = (n:number) => Math.min(1,Math.max(0,n))
function smooth(n:number) {
  const x = clamp(n)
  return x*x*(3-2*x)
}

// A panel may outlive the recording. Only the envelope and the visible line
// need to survive a frame, never the previous transcription.
let start = -1, last = 0, amplitude = 0, ending = -1
let previous = "", visible = "", available = 0
close.Connect(()=>{
  start = ending = -1
  amplitude = last = 0
  previous = visible = ""
})

// Show the latest words while recording and keep the caret in view when editing.
// Measure on changes only. Array.from keeps supplementary characters intact.
function line(text:string, width:number) {
  if (text===previous && width===available) return visible
  previous = text
  available = width
  const chars = Array.from(text)
  const caret = chars.indexOf("│")
  const anchor = caret<0 ? chars.length : caret
  const crop = (count:number) => {
    const from = Math.min(chars.length-count, Math.max(0,anchor-Math.floor(count*.68)))
    const end = from+count
    return (from>0?"…":"")+chars.slice(from,end).join("")+(end<chars.length?"…":"")
  }
  let lo = 1, hi = Math.min(96,chars.length)
  while (lo<hi) {
    const mid = Math.ceil((lo+hi)/2)
    if (measureText(crop(mid),16).width<=width-4) lo=mid
    else hi=mid-1
  }
  visible = crop(lo)
  return visible
}

function circle(x:number,y:number,r:number,color:Ink):DrawOp {
  return draw.roundedRect([x-r,y-r,2*r,2*r],r,color)
}

function badge(t:number,energy:number,review:boolean) {
  const ops:DrawOp[] = []
  const pulse = .5+.5*Math.sin(t*3)
  if (review) {
    ops.push(circle(26,26,21,"#69F7D124"),circle(26,26,17,"#74F5D5"),
      draw.strokeWith([[19,26],[24,31],[33,21]],false,2.5,"round","#0E3439"))
  } else {
    ops.push(circle(26,26,21+pulse+3*energy,"#6FDCFF16"),
      circle(26,26,19,"#64E6FF22"), circle(26,26,18,"#113656"),
      draw.roundedRect([22,15,8,14],4,"#AFF6FF"),
      draw.strokePath([path.moveTo([19,25]),path.cubicTo([19,35],[33,35],[33,25])],1.7,"round","#AFF6FF"),
      draw.line([26,33],[26,36],1.7,"round","#AFF6FF"),
      draw.line([23,36],[29,36],1.7,"round","#AFF6FF"))
  }
  return <imeCanvas w={52} h={52} ops={ops}/>
}

// Three strands share a tapered envelope. On release their endpoints meet
// to form a rotating ring, without making recognition wait for the animation.
function tide(t:number,energy:number,fold:number,width:number) {
  const ops:DrawOp[] = []
  const colors:Ink[] = ["#C88CFF","#769CFF","#62F5F3"]
  const glows:Ink[] = ["#C88CFF29","#769CFF38","#62F5F32B"]
  const strength = (7+2*Math.cos(t*3)+energy*12)
  for (let k=0;k<3;k++) {
    const points:Point[] = []
    for (let j=0;j<=40;j++) {
      const u = j/40, a = u*tau
      const wave = Math.sin(a*1.55-t*4.8+k*1.95)+.26*Math.sin(3*a+t*3.4+k)
      const y = strength*Math.sin(u*Math.PI)*wave
      const angle = (u*.31 + k/3)*tau+t*5
      points.push([4+(width-8)*u*(1-fold)+(width/2-4+12*Math.cos(angle))*fold,
        26+y*(1-fold)+12*Math.sin(angle)*fold])
    }
    ops.push(draw.strokeWith(points,false,6,"round",glows[k]),
      draw.strokeWith(points,false,1.8,"round",colors[k]))
  }
  return <imeCanvas w={width} h={52} ops={ops}/>
}

export default theme((s,ui)=>{
  const now = s.seconds
  if (start<0 || now<last) start=now
  const still = ui.reducedMotion || (now===0 && s.activity==="idle")
  const age = still ? 1 : now-start
  const t = still ? 0 : age
  const review = !!s.status
  const processing = !review && s.level===0
  const words = review || !!s.overlay
  const target = Math.sqrt(clamp((s.level-1)/99))
  const dt = Math.min(.12,Math.max(0,now-last))
  amplitude = still ? target : target+(amplitude-target)*Math.exp(-dt/(target>amplitude ? .045 : .20))
  last=now
  if (!processing) ending=-1
  else if (ending<0) ending=now
  const fold = processing ? (still?1:smooth((now-ending)/.18)) : 0

  const w = words ? s.maxWidth : Math.min(210,s.maxWidth), h = s.height
  const bloom = smooth(age/.11)
  const open = 1-Math.pow(1-clamp((age-.035)/.185),3)
  const reveal = smooth((age-.20)/.12)
  const height = 12+(h-28)*bloom
  const width = height+(w-16-height)*open
  const x = (w-width)/2, y = (h-height)/2
  // Canvas geometry has no retained layout tween across successive recordings.
  const r = height/2
  const shell:DrawOp[] = [
    draw.roundedRect([x-4,y-4,width+8,height+8],r+4,"#779DFF15"),
    draw.roundedRect([x-2,y-2,width+4,height+4],r+2,"#6D97FF26"),
    draw.roundedRect([x,y,width,height],r,"#84DAFF"),
    draw.roundedRect([x+1,y+1,width-2,height-2],r-1,"#161C37")
  ]
  if (open<.85) shell.push(circle(w/2,h/2,5*(1-smooth(open/.85)),"#BEFFFF"))
  const waveWidth = words ? 70 : w-96
  const textWidth = w-(review ? 102 : waveWidth+112)
  return <box w={w} h={h}>
    <imeFrame frameWidth={w}/>
    <imeCanvas key="shell" w={w} h={h} ops={shell}/>
    {reveal>0 && <box key={words?"transcript":"meter"} enter="none" exit="none" pin={{left:0,top:0}} w={w} h={h} opacity={reveal}>
      <box pin={{left:8,top:8}} w={w-16} h={h-16} radius={31}
        gradient={["#81F3FF","#455480","#B598FF"]} angle={18}/>
      <box pin={{left:9,top:9}} w={w-18} h={h-18} radius={30}
        gradient={["#102543F9","#10152CFB","#211940F8"]} angle={10}/>
      <box pin={{left:15,top:h/2-26}} w={52} h={52}>{badge(t,amplitude,review)}</box>
      {words && <col key={review?"edit":"words"} enter="none" exit="none" pin={{left:75,top:h/2-23}} w={textWidth} h={46} justify="center" gap={3} clip>
        <text size={16} color="#F4F9FF" noWrap>{line(s.overlay,textWidth)}</text>
        {review && <text size={12} color="#8CF7DD" noWrap>{s.status}</text>}
      </col>}
      {!review && <box key="wave" enter="none" exit="none" pin={{right:26,top:h/2-26}} w={waveWidth} h={52}>
        {tide(t,amplitude,fold,waveWidth)}
      </box>}
      {review && <imeRegion key="accept" enter="none" exit="none" pin={{left:12,top:h/2-26}} w={w-24} h={52}>
        <box w={w-24} h={52} radius={26} hover="#B1E9FF13" onPress={()=>ime.dispatch("confirm")}/>
      </imeRegion>}
    </box>}
  </box>
})
