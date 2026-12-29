import {message, post, window} from "@inkflow"
import {draw, path} from "../../sdk/graphics"
import type {DrawOp, Point} from "../../sdk/graphics"

// The original 128px poses and the 104px rush set share a keyboard baseline.
// All positions below use a 160 × 162 logical artboard, independent of DPI.
let options = {size:"regular", corner:"right", sleep:60, sparkles:true, counter:false, links:true, accent:"blue"}
const accents = {blue:"#82E2FF", pink:"#FF9EBF", mint:"#85F1C4"}
let scale = 1.5, placed = false, total = 0, hover = ""
let listening = false, level = 0, label = "", labelUntil = 0
let last = Date.now(), stroke = 0, combo = 0, interval = 0, left = false
let rushStart = 0, rushUntil = 0, thought = 0, pat = 0, cheer = 0, music = 0
let commit = 0, wakeAt = 0

function place() {
  const info = window("whale","state")
  if (!info.ready) return
  const w = 160*scale, h = 162*scale
  if (info.size && (info.size[0]!==w || info.size[1]!==h))
    window("whale","resizeInstant",w,h)
  if (info.backend === "wayland") {
    // Only the silhouette is interactive. Particles and the status chip pass clicks through.
    const bands = [[62,17,44,9],[54,26,60,12],[46,38,75,10],[42,48,84,11],
      [41,59,94,14],[24,73,114,18],[18,91,122,17],[21,108,118,15],[23,123,104,9]]
    window("whale","inputRegions",bands.map(b=>b.map(n=>Math.round(n*scale))))
  }
  if (options.corner !== "system") {
    const screens = window("whale","displays")
    const d = screens.find(item=>item.primary) || screens[0]
    if (d) {
      const x = d.position[0]/d.scale + (options.corner==="left" ? 12 : d.size[0]/d.scale-w-12)
      const y = (d.position[1]+d.size[1])/d.scale - h - 32
      window("whale","position",Math.round(x),Math.round(y))
    }
  }
  placed = true
}
function caption(text,ms) {
  label = text
  labelUntil = Date.now()+ms
}
function wake(now) {
  if (now-last >= options.sleep*1000) wakeAt = now
  last = now
}
function tap(now,strokes) {
  const gap = now-stroke
  if (gap>320 || gap<0) {
    combo=0
    interval=0
  } else if (gap>0) {
    interval=interval ? interval*.55+gap*.45 : gap
  }
  left = strokes%2===1
  stroke=now
  combo++
  thought=0
  pat=0
  // Continue the four-frame loop through a burst instead of restarting on every key.
  if (combo>=4 && interval<155) {
    if (now>=rushUntil) rushStart=now
    rushUntil=now+320
  }
}
message.Connect(body=>{
  const f=JSON.parse(body)
  options=f.options
  scale=options.size==="mini" ? 1 : options.size==="large" ? 2 : 1.5
  total=f.total
  listening=f.listening
  level=f.level/100
  const now=Date.now()
  if (f.cue!=="ready") wake(now)
  switch (f.cue) {
    case "tap": tap(now,f.strokes); break
    case "select": case "erase": thought=now; rushUntil=0; break
    case "commit": commit=now; thought=0; break
    case "celebrate": cheer=now; break
    case "music": music=now; break
    case "muted": caption("音效已静音",1500); break
    case "offline": caption("请开启打字音效",1800); break
    case "chinese": caption("中",840); break
    case "english": caption("EN",840); break
  }
})
function interact(part) {
  const now=Date.now()
  wake(now)
  if (part==="keyboard") {
    caption(total+" 字",2400)
  } else if (part==="head") {
    pat=now
    caption(total+" 字",1800)
  } else if (part==="tail") {
    cheer=now
    rushStart=now
    rushUntil=now+580
  } else if (part==="monitor") {
    if (options.links) post("audition")
    else caption("联动已关",1400)
  }
}

function pose(now) {
  const idle=now-last, age=now-stroke, sleep=idle-options.sleep*1000
  if (listening) return now%3600<145 ? "blink" : "watch-0"
  if (now-pat<760) return now-pat<180 ? "blink" : "nod"
  if (now<rushUntil) return "rush-"+(Math.floor((now-rushStart)/78)%4)
  if (now-thought<740) return now-thought<180 ? "think-0" : "think-1"
  if (age<Math.max(85,Math.min(170,(interval||280)*.55))) return left?"type-left":"type-right"
  if (age<540 || now-commit<480) return "type-down"
  if (now-wakeAt<600 || idle<1600) return "watch-0"
  if (sleep>=0) return "asleep"
  if (sleep>=-3500) return sleep< -2400 ? "yawn" : sleep< -900 ? "sleepy" : "nod"
  if (hover==="monitor") return "watch-0"
  if (hover==="tail") return "idle-up"
  const cycle=idle%3800
  if (cycle<145) return "blink"
  return cycle<1040 ? "idle-up" : cycle<2000 ? "idle-mid" : cycle<2850 ? "idle-low" : "idle-mid"
}

// One timer per view. Pick a lower cadence when only the idle poses change.
function tick() {
  if (!placed) place()
  const now=Date.now(), idle=now-last
  const active=listening || now<rushUntil || idle<1100
  task.delay(active ? 1/30 : idle>options.sleep*1000 ? .24 : .09,tick)
}
task.delay(.025,tick)

function details(now,bob) {
  const ops:DrawOp[]=[]
  const accent=accents[options.accent]
  const point=(x,y):Point=>[x*scale,y*scale]
  const spark=(x,y,r,c)=>{
    const points:Point[]=[]
    for(let i=0;i<8;i++) {
      const a=i*Math.PI/4, length=i%2?r*.33:r
      points.push(point(x+Math.cos(a)*length,y+Math.sin(a)*length))
    }
    ops.push(draw.fill(points,c))
  }
  const ring=(x,y,r)=>{
    ops.push(draw.roundedRect([(x-r)*scale,(y-r)*scale,r*2*scale,r*2*scale],r*scale,"#89DDFFCC"))
    ops.push(draw.roundedRect([(x-r*.6)*scale,(y-r*.68)*scale,r*.8*scale,r*.66*scale],r*.32*scale,"#FFFFFF"))
  }
  if (listening) {
    // Ear cups follow the head, leaving the tail, bangs and expression visible.
    const band=[path.moveTo(point(57,85)),path.cubicTo(point(50,16),point(133,16),point(127,85))]
    ops.push(draw.strokePath(band,5*scale,"round","#283D79"),draw.strokePath(band,2*scale,"round",accent))
    for (const x of [57,127]) {
      ops.push(draw.roundedRect([(x-6)*scale,73*scale,12*scale,19*scale],5*scale,"#1D3162"))
      ops.push(draw.roundedRect([(x-4)*scale,75*scale,8*scale,15*scale],4*scale,accent))
      const height=3+level*8
      ops.push(draw.roundedRect([(x-1)*scale,(82.5-height/2)*scale,2*scale,height*scale],scale,"#214676"))
    }
    const mic=[path.moveTo(point(127,89)),path.quadTo(point(126,103),point(104,101))]
    ops.push(draw.strokePath(mic,2*scale,"round","#203663"))
    ops.push(draw.roundedRect([99*scale,98.5*scale,10*scale,5*scale],2.5*scale,"#263E76"))
    ring(102,101,1.6)
  } else if (now-stroke<180 && now>=rushUntil && now-thought>740) {
    const x=left?70:96
    ops.push(draw.roundedRect([x*scale,(119-bob)*scale,6*scale,4*scale],scale,accent))
  }
  if (options.sparkles && (now<rushUntil || now-cheer<920 || now-commit<440)) {
    const burst=now<rushUntil || now-cheer<920
    for(let i=0;i<(burst?9:3);i++) {
      const f=burst ? ((now+193*i)%650)/650 : (now-commit)/440
      const x=i%2 ? 141+7*Math.sin(i+f) : 17+10*Math.sin(i-f)
      const y=78-(i%4)*11-28*f
      const size=Math.sin(f*Math.PI)
      if (i%3===0) ring(x,y,3.4*size)
      else spark(x,y,(i%2?6:4)*size,i%2?"#FFCD60":accent)
    }
  }
  if (now-pat<970) {
    for(let i=0;i<3;i++) {
      const f=(now-pat-i*120)/710
      if (f<0 || f>1) continue
      const x=45+i*9, y=43-26*f, r=(i===1?7:4)*Math.sin(Math.PI*f)
      const heart=[path.moveTo(point(x,y+r)),path.cubicTo(point(x-2*r,y-r*.2),point(x-r*.5,y-r*1.6),point(x,y-r*.45)),
        path.cubicTo(point(x+r*.5,y-r*1.6),point(x+2*r,y-r*.2),point(x,y+r)),path.close()]
      ops.push(draw.fillPath(heart,"#FF6497"),draw.strokePath(heart,scale,"round","#FFF8FC"))
    }
  }
  if (now-music<1000) {
    const y=64-30*(now-music)/1000
    ops.push(draw.stroke([point(25,y),point(25,y-10),point(35,y-12),point(35,y-2)],2*scale,"#7ABEFF"))
    ring(23,y,3)
    ring(33,y-2,3)
  }
  return ops
}
function hit(id,x,y,w,h) {
  return <box key={id} pin={{left:x*scale,top:y*scale}} w={w*scale} h={h*scale}
    onPress={()=>interact(id)} onHover={e=>{hover=e.entered?id:""}}/>
}
function status(now) {
  const text=now<labelUntil ? label : hover==="monitor" && options.links ? "试听音效" :
    hover==="keyboard" || options.counter ? total+" 字" : ""
  if (!listening && !text) return null
  return <box pin={{left:0,top:134*scale}} w={160*scale} h={22*scale} center>
    <row center radius={11*scale} h={20*scale} px={10*scale} gap={3*scale}
      fill="#172447F5" border="#AFD7FF" borderWidth={1}>
      {listening ? [4,7,10,6,11,8,4].map((a,i)=>
        <box key={i} w={2*scale} radius={scale} fill={i===3?"#FFB0C6":accents[options.accent]}
          h={scale*(2+a*level*(.78+.22*Math.sin(now*.016+i)))}/>) :
        <text size={10*scale} tabular weight={600} color="#F3FAFF">{text}</text>}
    </row>
  </box>
}
function scene() {
  const now=Date.now(), name=pose(now)
  const size=128*scale, w=160*scale, h=162*scale
  const pop=listening ? 0 : Math.max(0,1-(now-commit)/320)
  const bob=pop*4*Math.sin(pop*Math.PI)
  const ops=details(now,bob)
  return <box w={w} h={h}>
    <imeShader shader="whale.wgsl" textures={[name+".png"]} pending="hidden"
      pin={{left:16*scale,top:(10-bob)*scale}} w={size} h={size} fill="#FFFFFF"/>
    {ops.length>0 && <imeCanvas pin={{left:0,top:0}} w={w} h={h} ops={ops}/>}
    {status(now)}
    {now-last>=options.sleep*1000 && !listening &&
      <text pin={{left:121*scale,top:(20+2*Math.sin(now*.003))*scale}} size={12*scale} weight={700} color="#83BDFF">z Z</text>}
    {hit("monitor",16,72,45,47)}
    {hit("head",48,18,77,54)}
    {hit("tail",119,73,26,50)}
    <imeWindowRegion mode="drag" pin={{left:61*scale,top:72*scale}} w={58*scale} h={47*scale}/>
    {hit("keyboard",24,119,104,15)}
  </box>
}
export default {render:()=> <box/>, whale:scene}
