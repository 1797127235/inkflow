declare module "@ime/metrics" { export function measureText(text: string, size: number): { readonly width: number, readonly height: number } }
// Handwritten conservative subset, not declarations for all Rune components.
declare namespace JSX {
  interface Element { readonly __rune: unique symbol }
  interface ElementChildrenAttribute { children: {} }
  type Pin = { left?: number, top?: number, right?: number, bottom?: number }
  type BoxBase = {
    key?: string | number
    w?: number | "full"
    h?: number | "full"
    pin?: Pin
    radius?: number
    fill?: string
    opacity?: number
  }
  type Child = Element | readonly Child[] | false | null | undefined
  interface IntrinsicElements {
    imeFrame: { frameWidth:number }
    imeSticker: BoxBase & { assetName: string, imageWidth: number, imageHeight: number }
    imeCandidate: BoxBase & {candidateId:string,tileWidth:number,tileHeight:number,outlinePath:readonly import("./graphics").PathOp[],paint:import("./graphics").Ink,ink:import("./graphics").Ink,numberInk?:import("./graphics").Ink,labelX?:number,labelY?:number}
    box: BoxBase & { center?: boolean, children?: Child, onPress?: () => void }
    text: { key?: string, color?: string, size?: number, children?: string | number | (string|number)[] }
    imeCanvas: BoxBase & { ops: readonly import("./graphics").DrawOp[] }
    imePathText: BoxBase & { value: string, size: number, ink: import("./graphics").Ink, curve: readonly import("./graphics").PathOp[] }
  }
}
