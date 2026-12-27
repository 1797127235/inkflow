import {path,draw} from "./graphics"
import type {Ink,DrawOp,PathOp,Point} from "./graphics"
export {path,draw}
export type {Ink,DrawOp,PathOp,Point}
export type Candidate = Readonly<{
  id:string,ordinal:number,width:number,textWidth:number,height:number,baseline:number,selected:boolean
}>
export type Frame = Readonly<{
  items:readonly Candidate[],preedit:string,page:number,seconds:number,height:number,maxWidth:number,
  activity:"typing"|"selecting"|"idle"
}>
export function theme(view:(state:Frame)=>JSX.Element){
  let state:Frame
  return {update(value:Frame){state=value},render(){return view(state)}}
}
export function rounded(w:number,h:number,r:number):PathOp[]{
  return [path.moveTo([r,0]),path.lineTo([w-r,0]),path.quadTo([w,0],[w,r]),path.lineTo([w,h-r]),
    path.quadTo([w,h],[w-r,h]),path.lineTo([r,h]),path.quadTo([0,h],[0,h-r]),path.lineTo([0,r]),
    path.quadTo([0,0],[r,0]),path.close()]
}
export function tile(c:Candidate,x:number,y:number,w:number,h:number,outline:PathOp[],
    paint:Ink,ink:Ink,numberInk:Ink,labelX=w/2,labelY=h/2){
  return <imeCandidate key={c.id} candidateId={c.id} pin={{left:x,top:y}}
    tileWidth={w} tileHeight={h} labelX={labelX} labelY={labelY}
    outlinePath={outline} paint={paint} ink={ink} numberInk={numberInk}/>
}
export function art(w:number,h:number,ops:DrawOp[]){
  return <imeCanvas key="artwork" w={w} h={h} pin={{left:0,top:0}} ops={ops}/>
}
export function point(x:number,y:number,r:number,angle:number):Point {
  return [x+r*Math.cos(angle),y+r*Math.sin(angle)]
}
export function arc(x:number,y:number,r:number,start:number,end:number,n=28):Point[]{
  const pts:Point[]=[]
  for(let i=0;i<=n;i++)pts.push(point(x,y,r,start+(end-start)*i/n))
  return pts
}

// Images live in the current theme's assets/ directory. They never create hit regions.
export function sticker(name:string,x:number,y:number,w:number,h:number,opacity=1){
  return <imeSticker assetName={name} pin={{left:x,top:y}} imageWidth={w} imageHeight={h} opacity={opacity}/>
}

// Repeated names hold a pose. Pass elapsed time relative to an event for a one-shot.
export function animation(seconds:number,frames:readonly string[],fps:number,
                          x:number,y:number,w:number,h:number,loop=true){
  if(!frames.length || !(fps>0 && fps<=24)) throw new Error("E_ANIMATION")
  const tick=Math.floor(Math.max(0,seconds)*fps)
  return sticker(frames[loop?tick%frames.length:Math.min(tick,frames.length-1)],x,y,w,h)
}
