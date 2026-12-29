const colors = ["#1169ca", "#b04417", "#7242ce", "#087a62", "#ac2d67", "#52620b", "#ad3453", "#006f8e", "#9b4b00", "#7040cf", "#077573", "#4756b9", "#b32445"];
export function colorOf(name: string) {
  let hash = 0;
  for (const c of name) hash = (hash * 31 + c.charCodeAt(0)) >>> 0;
  return colors[hash % colors.length]!;
}

export interface StageBox {
  a: number; d: number; e: number; f: number;
  left: number; top: number; right: number; bottom: number; scene: string;
}
export function stagePosition(box: StageBox, point: {x: number; y: number; scene: string}) {
  const x = box.a * point.x + box.e;
  const y = box.d * point.y + box.f;
  return box.scene === point.scene && x >= box.left && x <= box.right && y >= box.top && y <= box.bottom ? {x, y} : null;
}
