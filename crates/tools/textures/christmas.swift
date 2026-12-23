// CHRISTMAS の模様（xm_*.png）を作る。手本は hills.swift と harbor.swift
//   swiftc -O crates/tools/textures/christmas.swift -o build/fps/christmas-textures && build/fps/christmas-textures crates/tools/textures
// 資料の番号は crates/tools/maps/christmas-refs.md の # を指す
import AppKit

let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "."

struct Color {
    var r, g, b: Double
    init(_ r: Double, _ g: Double, _ b: Double) { (self.r, self.g, self.b) = (r, g, b) }
    static func * (c: Color, k: Double) -> Color { Color(c.r * k, c.g * k, c.b * k) }
    func mix(_ o: Color, _ t: Double) -> Color { Color(r + (o.r - r) * t, g + (o.g - g) * t, b + (o.b - b) * t) }
    var ns: NSColor { NSColor(deviceRed: r / 255, green: g / 255, blue: b / 255, alpha: 1) }
}

func hash(_ x: Int, _ y: Int, _ seed: Int) -> Double {
    var h = UInt32(truncatingIfNeeded: x &* 374_761_393 &+ y &* 668_265_263 &+ seed &* 2_147_483_647)
    h = (h ^ (h >> 13)) &* 1_274_126_177
    return Double((h ^ (h >> 16)) & 0xFFFF) / 65535
}

// 上下左右がつながる雑音。period は画像 1 枚の中の升の数
func noise(_ u: Double, _ v: Double, _ period: Int, _ seed: Int) -> Double {
    let (x, y) = (u * Double(period), v * Double(period))
    let (xi, yi) = (Int(floor(x)), Int(floor(y)))
    let (fx, fy) = (x - floor(x), y - floor(y))
    let (sx, sy) = (fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy))
    let at = { (i: Int, j: Int) in hash(((xi + i) % period + period) % period, ((yi + j) % period + period) % period, seed) }
    return (at(0, 0) * (1 - sx) + at(1, 0) * sx) * (1 - sy) + (at(0, 1) * (1 - sx) + at(1, 1) * sx) * sy
}

func cloud(_ u: Double, _ v: Double, _ period: Int, _ seed: Int, _ octaves: Int = 4) -> Double {
    var (sum, weight, total, p) = (0.0, 1.0, 0.0, period)
    for i in 0..<octaves {
        sum += noise(u, v, p, seed + i * 17) * weight
        total += weight
        weight *= 0.5
        p *= 2
    }
    return sum / total
}

// 絵を描いてから、画素ごとに色を変えて書き出す。
// 横長の面は、横に並べる正方形 tiles 枚（<名前>_0 から）に分ける。1 枚を面に引き伸ばすと、遠くで字がつぶれる。
// draw は 1 枚に縮めたつもりの座標（横も縦も size）で描く
func texture(_ name: String, _ size: Int, tiles: Int = 1, draw: (CGFloat) -> Void = { _ in }, pixel: (Double, Double, Color) -> Color) {
    let wide = size * tiles
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: wide, pixelsHigh: size, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: wide * 4, bitsPerPixel: 32)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSColor.black.setFill()
    NSRect(x: 0, y: 0, width: wide, height: size).fill()
    NSGraphicsContext.current!.cgContext.scaleBy(x: CGFloat(tiles), y: 1)
    draw(CGFloat(size))
    NSGraphicsContext.current?.flushGraphics()
    let data = rep.bitmapData!
    for y in 0..<size {
        for x in 0..<wide {
            let p = data + (y * wide + x) * 4
            let c = pixel((Double(x) + 0.5) / Double(wide), (Double(y) + 0.5) / Double(size), Color(Double(p[0]), Double(p[1]), Double(p[2])))
            p[0] = UInt8(max(0, min(255, c.r)))
            p[1] = UInt8(max(0, min(255, c.g)))
            p[2] = UInt8(max(0, min(255, c.b)))
            p[3] = 255
        }
    }
    for tile in 0..<tiles {
        let part = NSBitmapImageRep(cgImage: rep.cgImage!.cropping(to: CGRect(x: tile * size, y: 0, width: size, height: size))!)
        let file = tiles == 1 ? name : "\(name)_\(tile)"
        try! part.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "\(out)/\(file).png"))
    }
}

func fill(_ c: Color, _ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) {
    c.ns.setFill()
    NSRect(x: x, y: y, width: w, height: h).fill()
}

// 中央ぞろえの字。面の横と縦の比（aspect）に伸ばして貼られるので、横を縮めて描く
func text(_ string: String, _ size: CGFloat, _ color: Color, _ x: CGFloat, _ y: CGFloat, aspect: CGFloat = 1, font: String = "HiraginoSans-W8", anchor: CGFloat = 0.5, kern: CGFloat = 0, fit: CGFloat = 0) {
    let attributes: [NSAttributedString.Key: Any] = [.font: NSFont(name: font, size: size) ?? NSFont.boldSystemFont(ofSize: size), .foregroundColor: color.ns, .kern: kern]
    let line = NSAttributedString(string: string, attributes: attributes)
    let bounds = line.size()
    let context = NSGraphicsContext.current!.cgContext
    context.saveGState()
    context.translateBy(x: x, y: y)
    // fit より広ければ、横を詰める
    let squeeze = fit > 0 && bounds.width / aspect > fit ? fit / (bounds.width / aspect) : 1
    context.scaleBy(x: squeeze / aspect, y: 1)
    line.draw(at: NSPoint(x: -bounds.width * anchor, y: -bounds.height / 2))
    context.restoreGState()
}

// 塗装のはげと汚れ
func worn(_ c: Color, _ u: Double, _ v: Double, _ seed: Int, rust: Double = 0.5) -> Color {
    let dirt = cloud(u, v, 4, seed)
    let chips = cloud(u, v, 24, seed + 5, 3)
    var c = c * (0.82 + dirt * 0.3)
    if chips > 1 - rust * 0.36 {
        c = c.mix(Color(96, 58, 38), min(1, (chips - (1 - rust * 0.36)) * 9))
    }
    return c
}

let gothic = "HiraginoSans-W7"
let condensed = "DINCondensed-Bold"
let helvetica = "HelveticaNeue-CondensedBold"

func ring(_ color: Color, _ x: CGFloat, _ y: CGFloat, _ rx: CGFloat, _ ry: CGFloat, _ width: CGFloat) {
    color.ns.setStroke()
    let path = NSBezierPath(ovalIn: NSRect(x: x - rx, y: y - ry, width: rx * 2, height: ry * 2))
    path.lineWidth = width
    path.stroke()
}

func disc(_ color: Color, _ x: CGFloat, _ y: CGFloat, _ rx: CGFloat, _ ry: CGFloat) {
    color.ns.setFill()
    NSBezierPath(ovalIn: NSRect(x: x - rx, y: y - ry, width: rx * 2, height: ry * 2)).fill()
}

func stroke(_ color: Color, _ points: [(CGFloat, CGFloat)], _ width: CGFloat) {
    color.ns.setStroke()
    let path = NSBezierPath()
    path.move(to: NSPoint(x: points[0].0, y: points[0].1))
    points.dropFirst().forEach { path.line(to: NSPoint(x: $0.0, y: $0.1)) }
    path.lineWidth = width
    path.lineCapStyle = .round
    path.lineJoinStyle = .round
    path.stroke()
}

// ---- 道具 ----
func clamp01(_ x: Double) -> Double { min(1, max(0, x)) }
func smooth(_ a: Double, _ b: Double, _ x: Double) -> Double {
    let t = clamp01((x - a) / (b - a))
    return t * t * (3 - 2 * t)
}
func frac(_ x: Double) -> Double { x - floor(x) }
func lerp(_ a: Double, _ b: Double, _ t: Double) -> Double { a + (b - a) * t }
func gray(_ v: Double) -> Color { Color(v, v, v) }

// 縦横の周期が別の雑音
func noise2(_ u: Double, _ v: Double, _ pu: Int, _ pv: Int, _ seed: Int) -> Double {
    let (x, y) = (u * Double(pu), v * Double(pv))
    let (xi, yi) = (Int(floor(x)), Int(floor(y)))
    let (fx, fy) = (x - floor(x), y - floor(y))
    let (sx, sy) = (fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy))
    let at = { (i: Int, j: Int) in hash(((xi + i) % pu + pu) % pu, ((yi + j) % pv + pv) % pv, seed) }
    return (at(0, 0) * (1 - sx) + at(1, 0) * sx) * (1 - sy) + (at(0, 1) * (1 - sx) + at(1, 1) * sx) * sy
}

// 升目。rowShift は奇数行を横にずらす割合
struct Cell { var ix: Int; var iy: Int; var fx: Double; var fy: Double }
func cell(_ u: Double, _ v: Double, _ cols: Int, _ rows: Int, rowShift: Double = 0) -> Cell {
    let y = v * Double(rows)
    let iy = Int(floor(y))
    let x = u * Double(cols) + (iy % 2 != 0 ? rowShift : 0)
    let ix = Int(floor(x))
    return Cell(ix: ((ix % cols) + cols) % cols, iy: iy, fx: x - floor(x), fy: y - floor(y))
}
// 升の縁までの距離（m）
func edgeDist(_ c: Cell, _ wm: Double, _ hm: Double) -> Double {
    min(min(c.fx, 1 - c.fx) * wm, min(c.fy, 1 - c.fy) * hm)
}
// 目地（幅 jw m）の中なら 1
func jmask(_ c: Cell, _ wm: Double, _ hm: Double, _ jw: Double) -> Double {
    1 - clamp01((edgeDist(c, wm, hm) - jw / 2) / 0.004)
}

// 点の雑音（葉・小石）。d は升の単位の距離
func voronoi(_ u: Double, _ v: Double, _ n: Int, _ seed: Int) -> (d: Double, id: Double, dx: Double, dy: Double) {
    let (x, y) = (u * Double(n), v * Double(n))
    let (xi, yi) = (Int(floor(x)), Int(floor(y)))
    var best = (d: 9.0, id: 0.0, dx: 0.0, dy: 0.0)
    for j in -1...1 {
        for i in -1...1 {
            let (wx, wy) = (((xi + i) % n + n) % n, ((yi + j) % n + n) % n)
            let px = Double(xi + i) + hash(wx, wy, seed)
            let py = Double(yi + j) + hash(wx, wy, seed + 1)
            let d = ((x - px) * (x - px) + (y - py) * (y - py)).squareRoot()
            if d < best.d { best = (d, hash(wx, wy, seed + 2), x - px, y - py) }
        }
    }
    return best
}

// うっすらした汚れ。下ほど濃い
func grime(_ c: Color, _ u: Double, _ v: Double, _ seed: Int, _ amount: Double = 0.12) -> Color {
    let d = cloud(u, v, 4, seed, 3)
    let low = 0.6 + v * 0.8
    return c * (1 - amount * low * (0.4 + d * 1.2) + amount * 0.5)
}


func brushed(_ base: Color, _ u: Double, _ v: Double, _ size: Double, _ seed: Int, horizontal: Bool = true, amount: Double = 0.05) -> Color {
    let n = horizontal ? hash(0, Int(v * size), seed) : hash(Int(u * size), 0, seed)
    let n2 = horizontal ? noise2(u, v, 3, Int(size / 2), seed) : noise2(u, v, Int(size / 2), 3, seed)
    return base * (1 - amount + n * amount * 1.2 + n2 * amount * 0.8)
}

// ---- 材質を足す表 ----
var materials: [(String, String)] = []
func mat(_ name: String, _ size: Int, meters: Double? = nil, bump: Double) {
    let m = meters.map { ",\"meters\":\($0 == floor($0) ? String(Int($0)) : String($0))" } ?? ""
    materials.append((name, "{\"size\":\(size)\(m),\"bump\":\(bump)}"))
}
// 繰り返す模様
func tile(_ name: String, _ size: Int, _ meters: Double, bump: Double, pixel: @escaping (Double, Double, Color) -> Color) {
    texture(name, size, pixel: pixel)
    mat(name, size, meters: meters, bump: bump)
}

// ---- 1 面に貼る絵 ----
// 面の W × H m を、座標が m の単位で描ける（原点は左下、k は 1 m あたりの画素数）。
// 横長の看板は H 四方の正方形 tiles 枚に分かれる
func sheet(_ name: String, _ W: Double, _ H: Double, _ size: Int, tiles: Int = 1, back: Color, bump: Double = 0.05, draw: @escaping (CGFloat) -> Void, pixel: @escaping (Double, Double, Color) -> Color) {
    let k = CGFloat(size) / CGFloat(H)
    texture(name, size, tiles: tiles, draw: { s in
        let ctx = NSGraphicsContext.current!.cgContext
        ctx.saveGState()
        ctx.scaleBy(x: CGFloat(H / W), y: 1)
        fill(back, 0, 0, k * CGFloat(W), s)
        draw(k)
        ctx.restoreGState()
    }, pixel: pixel)
    if tiles == 1 { mat(name, size, bump: bump) } else { for i in 0..<tiles { mat("\(name)_\(i)", size, bump: bump) } }
}

func R(_ c: Color, _ x: Double, _ y: Double, _ w: Double, _ h: Double, _ k: CGFloat) {
    fill(c, CGFloat(x) * k, CGFloat(y) * k, CGFloat(w) * k, CGFloat(h) * k)
}
func T(_ s: String, _ size: Double, _ c: Color, _ x: Double, _ y: Double, _ k: CGFloat, font: String = "HiraginoSans-W6", anchor: CGFloat = 0.5, kern: Double = 0, fit: Double = 0) {
    text(s, CGFloat(size) * k, c, CGFloat(x) * k, CGFloat(y) * k, aspect: 1, font: font, anchor: anchor, kern: CGFloat(kern) * k, fit: CGFloat(fit) * k)
}
func L(_ c: Color, _ pts: [(Double, Double)], _ w: Double, _ k: CGFloat) {
    stroke(c, pts.map { (CGFloat($0.0) * k, CGFloat($0.1) * k) }, CGFloat(w) * k)
}
func D(_ c: Color, _ x: Double, _ y: Double, _ rx: Double, _ ry: Double, _ k: CGFloat) {
    disc(c, CGFloat(x) * k, CGFloat(y) * k, CGFloat(rx) * k, CGFloat(ry) * k)
}
func O(_ c: Color, _ x: Double, _ y: Double, _ rx: Double, _ ry: Double, _ w: Double, _ k: CGFloat) {
    ring(c, CGFloat(x) * k, CGFloat(y) * k, CGFloat(rx) * k, CGFloat(ry) * k, CGFloat(w) * k)
}
func G(_ a: Color, _ b: Color, _ x: Double, _ y: Double, _ w: Double, _ h: Double, _ angle: CGFloat, _ k: CGFloat) {
    NSGradient(starting: a.ns, ending: b.ns)!.draw(in: NSRect(x: CGFloat(x) * k, y: CGFloat(y) * k, width: CGFloat(w) * k, height: CGFloat(h) * k), angle: angle)
}
func RG(_ a: Color, _ b: Color, _ x: Double, _ y: Double, _ r: Double, _ k: CGFloat) {
    NSGradient(starting: a.ns, ending: b.ns)!.draw(fromCenter: NSPoint(x: CGFloat(x) * k, y: CGFloat(y) * k), radius: 0, toCenter: NSPoint(x: CGFloat(x) * k, y: CGFloat(y) * k), radius: CGFloat(r) * k, options: [])
}

// ---- CHRISTMAS 用の道具 ----
func mixc(_ a: Color, _ b: Color, _ t: Double) -> Color { a.mix(b, clamp01(t)) }
func rectD(_ x: Double, _ y: Double, _ x0: Double, _ x1: Double, _ y0: Double, _ y1: Double) -> Double {
    let dx = max(x0 - x, 0, x - x1), dy = max(y0 - y, 0, y - y1)
    return (dx * dx + dy * dy).squareRoot()
}
// 線分 (ax,ay)-(bx,by) までの距離
func segD(_ x: Double, _ y: Double, _ ax: Double, _ ay: Double, _ bx: Double, _ by: Double) -> Double {
    let (vx, vy) = (bx - ax, by - ay)
    let t = clamp01(((x - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy))
    let (px, py) = (ax + vx * t - x, ay + vy * t - y)
    return (px * px + py * py).squareRoot()
}
func speck(_ u: Double, _ v: Double, _ size: Double, _ seed: Int) -> Double { hash(Int(u * size), Int(v * size), seed) }

struct RNG {
    var s: UInt64
    init(_ seed: Int) { s = UInt64(truncatingIfNeeded: seed) &* 6364136223846793005 &+ 1442695040888963407 }
    mutating func next() -> Double {
        s = s &* 6364136223846793005 &+ 1442695040888963407
        return Double((s >> 33) & 0xFFFFFF) / Double(0x1000000)
    }
    mutating func range(_ a: Double, _ b: Double) -> Double { a + (b - a) * next() }
}

// 上下左右がつながるように 9 回ずらして描く
func wrapped(_ s: CGFloat, _ body: () -> Void) {
    let ctx = NSGraphicsContext.current!.cgContext
    for dx in -1...1 {
        for dy in -1...1 {
            ctx.saveGState()
            ctx.translateBy(x: CGFloat(dx) * s, y: CGFloat(dy) * s)
            body()
            ctx.restoreGState()
        }
    }
}

// 1 行ぶんの切れ目。幅 lo〜hi m の不揃いな石を、ちょうど total m になるまで並べる
func cuts(_ total: Double, _ lo: Double, _ hi: Double, _ seed: Int) -> [Double] {
    var r = RNG(seed)
    var edges = [0.0]
    var x = 0.0
    while true {
        let w = r.range(lo, hi)
        if total - (x + w) < lo { break }
        x += w
        edges.append(x)
    }
    edges.append(total)
    return edges
}
func cutIndex(_ edges: [Double], _ x: Double) -> Int {
    var i = 0
    while i + 2 < edges.count && x >= edges[i + 1] { i += 1 }
    return i
}

// 雪（青みのある白）
let snowColor = Color(214, 222, 232)

// ---- 繰り返す模様 ----

// 広場の小舗石。#76 #77 #79：Kleinpflaster 9〜11 cm の花崗岩、目地 5〜10 mm、扇形（Segmentbogen）の弧の幅 1.1〜1.35 m。
// 弧の幅 1.2 m、石 約 9.5 cm、弧の段差 30 cm。2.4 m 四方に弧が 2 つ × 8 段
tile("xm_cobble", 1024, 2.4, bump: 1.6) { u, v, _ in
    let X = u * 2.4, Y = (1 - v) * 2.4
    let P = 0.3, W = 1.2, R0 = 0.74
    var best: (cy: Double, d: Double, cx: Double, arc: Int)? = nil
    let j0 = Int(floor(Y / P))
    for j in (j0 - 3)...(j0 + 3) {
        let cy = Double(j) * P
        let dy = Y - cy
        if abs(dy) >= R0 { continue }
        let jj = ((j % 8) + 8) % 8
        let off = jj % 2 == 0 ? 0.0 : W / 2
        for i in -1...3 {
            let cx = off + Double(i) * W
            let dx = X - cx
            let d = (dx * dx + dy * dy).squareRoot()
            if d >= R0 { continue }
            if best == nil || cy > best!.cy || (cy == best!.cy && d < best!.d) {
                best = (cy, d, cx, jj * 2 + ((i % 2) + 2) % 2)
            }
        }
    }
    guard let b = best else { return Color(60, 58, 56) }
    let dx = X - b.cx, dy = Y - b.cy
    let ringPos = (R0 - b.d) / 0.1
    let ring = Int(floor(ringPos)), fr = ringPos - floor(ringPos)
    let theta = atan2(dx, -dy)
    let along = b.d * theta / 0.095 + hash(ring, b.arc, 3) * 4
    let idx = Int(floor(along)), fa = along - floor(along)
    let id = hash(idx, ring * 31 + b.arc, 11), id2 = hash(idx, ring * 31 + b.arc, 12)
    let e = min(min(fr, 1 - fr) * 0.1, min(fa, 1 - fa) * 0.095)
    let n = cloud(u, v, 60, 5, 2)
    let inset = 0.0022 + 0.0022 * hash(idx, ring, 13) + 0.003 * n
    // 石の色は灰系。ときどき青みや赤みが混じる
    var stone = Color(138, 136, 132).mix(Color(160, 154, 146), id)
    if id2 > 0.82 { stone = stone.mix(Color(120, 124, 130), 0.4) }
    if id2 < 0.1 { stone = stone.mix(Color(160, 138, 126), 0.3) }
    stone = stone * (0.88 + 0.22 * cloud(u, v, 40, 7, 3))
    let sp = speck(u, v, 1024, 21)
    if sp > 0.9 { stone = stone * 1.18 } else if sp < 0.1 { stone = stone * 0.8 }
    // 割り肌のふくらみ：縁が暗く、中が明るい
    stone = stone * (0.82 + 0.22 * smooth(inset, inset + 0.03, e))
    // 目地：暗い砂。うっすら雪
    var joint = Color(70, 66, 62) * (0.8 + 0.4 * cloud(u, v, 48, 9, 2))
    let snow = smooth(0.6, 0.76, cloud(u, v, 24, 31, 3))
    joint = joint.mix(snowColor, 0.45 * snow)
    let t = smooth(inset - 0.001, inset + 0.002, e)
    var c = joint.mix(stone, t)
    // 石の上の雪のかけら
    if t > 0.5 && snow > 0.9 && sp > 0.7 { c = c.mix(snowColor, 0.2) }
    return c
}

// 電車の通りの大舗石。#75 #79：Großpflaster 16×14 cm 前後、列（Reihenverband）、目地 10 mm。2.4 m 四方で 15 列 × 16 段
tile("xm_setts", 1024, 2.4, bump: 1.4) { u, v, _ in
    let c = cell(u, v, 15, 16, rowShift: 0.5)
    let id = hash(c.ix, c.iy, 41), id2 = hash(c.ix, c.iy, 42)
    var stone = Color(108, 106, 104).mix(Color(134, 130, 124), id)
    if id2 > 0.85 { stone = stone.mix(Color(94, 98, 106), 0.6) }
    stone = stone * (0.86 + 0.24 * cloud(u, v, 36, 43, 3))
    let sp = speck(u, v, 1024, 44)
    if sp > 0.9 { stone = stone * 1.16 } else if sp < 0.1 { stone = stone * 0.82 }
    // 車輪で磨かれた縁と、ぬれた黒ずみ
    stone = stone * (0.9 + 0.1 * smooth(0.3, 0.8, cloud(u, v, 5, 45)))
    let e = edgeDist(c, 0.16, 0.15)
    let inset = 0.0045 + 0.004 * hash(c.ix, c.iy, 46) + 0.004 * cloud(u, v, 50, 47, 2)
    stone = stone * (0.72 + 0.3 * smooth(inset, inset + 0.035, e))
    var joint = Color(60, 58, 56) * (0.8 + 0.4 * cloud(u, v, 48, 49, 2))
    let snow = smooth(0.58, 0.72, cloud(u, v, 20, 51, 3))
    joint = joint.mix(snowColor, 0.6 * snow)
    return joint.mix(stone, smooth(inset - 0.001, inset + 0.002, e))
}

// 屋台の板壁。#56 #63：RAL 8011（こげ茶）。縦張り 12 cm（資料なし）、釘は 3 段（資料なし）。1.2 m に 10 枚
tile("xm_hut_wood", 512, 1.2, bump: 0.9) { u, v, _ in
    let X = u * 1.2, Y = (1 - v) * 1.2
    let board = Int(floor(X / 0.12)), fx = X / 0.12 - floor(X / 0.12)
    let id = hash(board, 0, 61)
    var c = Color(92, 60, 42).mix(Color(112, 76, 54), id)
    if hash(board, 1, 62) > 0.8 { c = c.mix(Color(70, 46, 34), 0.5) }
    // 木目：縦に長い筋
    let grain = noise2(u, v, 10 * 18, 5, 63 + board)
    let ring = sin((fx * 5 + grain * 6 + id * 9) * 3.14159) * 0.5 + 0.5
    c = c * (0.84 + grain * 0.2 + ring * 0.1)
    // 節
    if hash(board, 2, 64) > 0.55 {
        let ky = hash(board, 3, 65) * 1.2, kx = 0.3 + 0.4 * hash(board, 4, 66)
        let dx = (fx - kx) * 0.12 * 1.0, dy = (Y - ky) * 0.5
        let r = (dx * dx + dy * dy).squareRoot()
        if r < 0.026 { c = c * (0.62 + 0.38 * smooth(0.0, 0.026, r) + 0.08 * sin(r * 380)) }
    }
    c = c * (0.94 + 0.12 * cloud(u, v, 5, 67, 3))
    // 縁がやや丸い。板の間は暗い
    c = c * (0.86 + 0.14 * smooth(0.0, 0.12, min(fx, 1 - fx)))
    let gap = min(fx, 1 - fx) * 0.12
    if gap < 0.0028 { c = Color(26, 18, 14) }
    // 釘：高さ 0.15 / 0.6 / 1.05 m に 1 つ
    for ny in [0.15, 0.6, 1.05] {
        let dx = (fx - 0.5) * 0.12, dy = Y - ny
        let r = (dx * dx + dy * dy).squareRoot()
        if r < 0.0042 { c = Color(46, 44, 44) * (0.9 + 0.4 * (dx < 0 ? 1 : 0.5)) }
        else if r < 0.0075 { c = c * 0.7 }
        else if dy < 0 && dy > -0.07 && abs(dx) < 0.0022 { c = c.mix(Color(96, 56, 34), 0.5) }
    }
    return c
}

// 屋台の屋根のこけら板。#56：ヒマラヤスギ、幅 5〜35 cm の不揃い、段の見せ幅 16 cm。1.28 m に 8 段。薄く雪
let roofRows: [[Double]] = (0..<8).map { cuts(1.28, 0.05, 0.35, 700 + $0) }
tile("xm_hut_roof", 512, 1.28, bump: 1.2) { u, v, _ in
    let X = u * 1.28, Y = v * 1.28
    let row = min(7, Int(Y / 0.16)), fy = Y / 0.16 - Double(row)
    let edges = roofRows[row]
    let k = cutIndex(edges, X)
    let w = edges[k + 1] - edges[k]
    let fxm = X - edges[k]
    let id = hash(k, row, 71)
    var c = Color(122, 94, 70).mix(Color(88, 66, 50), id)
    if hash(k, row, 72) > 0.8 { c = c.mix(Color(138, 112, 88), 0.5) }
    // 縦の木目
    let grain = noise2(u, v, 200, 5, 73 + row)
    c = c * (0.9 + grain * 0.16)
    c = c.mix(Color(112, 100, 90), 0.25)
    // 下の端はやや欠ける
    let cut = 0.95 + 0.04 * hash(k, row, 74)
    var shade = 1.0
    // 上の段の下に隠れた部分の影
    shade *= 0.66 + 0.34 * smooth(0.0, 0.34, fy)
    if fy > cut {
        c = c * 0.45
    } else if fy > cut - 0.08 {
        c = c * 1.14
    }
    // 縦の継ぎ目
    if min(fxm, w - fxm) < 0.0024 { c = Color(24, 18, 14) }
    var out = c * shade
    // 雪：下の段の端に少しずつ、上のほうに薄く
    let sn = smooth(0.62, 0.8, cloud(u, v, 9, 75, 4)) * (0.4 + 0.6 * speck(u, v, 512, 76))
    out = out.mix(Color(226, 232, 240), 0.5 * sn * smooth(0.0, 0.5, 1 - fy + 0.15))
    return out
}

// カウンターの板。横張り 14 cm（資料なし）、少し明るい茶。1 m に 7 枚。カップの輪じみ
tile("xm_counter", 512, 1.0, bump: 0.5) { u, v, _ in
    let X = u, Y = (1 - v)
    let board = Int(floor(v * 7)), fy = v * 7 - floor(v * 7)
    let id = hash(board, 0, 81)
    var c = Color(150, 106, 72).mix(Color(128, 88, 58), id)
    let grain = noise2(u, v, 5, 7 * 22, 82 + board)
    let ring = sin((fy * 6 + grain * 7 + id * 8) * 3.14159) * 0.5 + 0.5
    c = c * (0.86 + grain * 0.2 + ring * 0.08)
    c = c * (0.92 + 0.14 * cloud(u, v, 6, 83, 3))
    c = c * (0.9 + 0.1 * smooth(0, 0.14, min(fy, 1 - fy)))
    if min(fy, 1 - fy) * (1.0 / 7) < 0.0018 { c = Color(34, 22, 16) }
    // 手ずれで明るい帯
    c = c * (1 + 0.08 * smooth(0.5, 0.9, cloud(u, v, 3, 84, 2)))
    // カップの輪じみ
    for (cx, cy, r) in [(0.3, 0.4, 0.04), (0.7, 0.15, 0.036), (0.82, 0.75, 0.04), (0.12, 0.88, 0.035)] {
        let dx = X - cx, dy = Y - cy
        let d = (dx * dx + dy * dy).squareRoot()
        if abs(d - r) < 0.0032 { c = c * 0.7 }
        else if d < r { c = c * 0.96 }
    }
    // 小さな傷
    if speck(u, v, 512, 85) > 0.995 { c = c * 0.7 }
    return c
}

// 教会の赤い砂岩の切石積み。#81 #82：赤い砂岩（鉄分）、段の高さ 40 cm（資料なし）、目地 約 8 mm。2.4 m に 6 段。雨だれの汚れ
let sandRows: [[Double]] = (0..<6).map { cuts(2.4, 0.45, 1.1, 800 + $0) }
tile("xm_sandstone", 1024, 2.4, bump: 1.1) { u, v, _ in
    let X = u * 2.4
    let row = min(5, Int(v * 6)), fy = v * 6 - Double(row)
    let edges = sandRows[row]
    let k = cutIndex(edges, X)
    let w = edges[k + 1] - edges[k]
    let fxm = X - edges[k]
    let id = hash(k, row, 91), id2 = hash(k, row, 92)
    var c = Color(142, 88, 74).mix(Color(158, 100, 82), id)
    if id2 > 0.8 { c = c.mix(Color(124, 78, 68), 0.6) }
    if id2 < 0.1 { c = c.mix(Color(170, 130, 98), 0.4) }
    // 層（横の筋）と粒
    c = c * (0.95 + 0.1 * noise2(u, v, 6, 110, 93))
    c = c * (0.88 + 0.24 * cloud(u, v, 14, 94, 4))
    let sp = speck(u, v, 1024, 95)
    if sp > 0.85 { c = c * 1.14 } else if sp < 0.15 { c = c * 0.8 }
    // 石の縁の面取り
    let e = min(min(fxm, w - fxm), min(fy, 1 - fy) * 0.4)
    c = c * (0.8 + 0.22 * smooth(0.004, 0.03, e))
    // 雨だれ：縦の筋が、段の下側ほど濃い
    let streak = noise2(u, v, 220, 3, 96) * (0.6 + 0.4 * cloud(u, v, 8, 90, 2))
    let drip = smooth(0.5, 0.8, streak) * (0.2 + 0.8 * fy * fy)
    c = mixc(c, Color(70, 58, 52), 0.3 * drip)
    // 黒ずみと緑の苔のしみ
    let dirt = smooth(0.6, 0.8, cloud(u, v, 5, 97, 3))
    c = mixc(c, Color(72, 64, 58), 0.4 * dirt)
    let moss = smooth(0.72, 0.86, cloud(u, v, 9, 98, 3)) * fy
    c = mixc(c, Color(74, 82, 56), 0.35 * moss)
    // 目地：灰色がかった石灰モルタル。段の下に影
    let jx = min(fxm, w - fxm) < 0.0042
    let jy = fy * 0.4 < 0.0042 || (1 - fy) * 0.4 < 0.0042
    if jx || jy {
        return Color(168, 148, 130) * (0.8 + 0.3 * cloud(u, v, 40, 99, 2)) * (jy && fy < 0.5 ? 0.8 : 1.0)
    }
    return c
}

// ---- 家の壁 ----
// 6.4 m 四方：階高 3.2 m × 2 階、窓 2 列（間隔 3.2 m）。窓 1.2×1.6 m 程度（資料なし）。#84 #85 #87
// 絵の下端が床の高さ。0 = 灯りの窓、1 = カーテンを閉めた窓、2 = 暗い窓
func windowAt(_ dx: Double, _ ly: Double, hw: Double, y0: Double, y1: Double, frame: Color, fw: Double, cols: Int, rows: Int, state: Int, id: Int, u: Double, v: Double) -> Color? {
    if abs(dx) >= hw || ly <= y0 || ly >= y1 { return nil }
    let ex = hw - abs(dx), ey = min(ly - y0, y1 - ly)
    let wood = 0.94 + 0.08 * noise2(u, v, 12, 90, id + 5)
    if ex < fw || ey < fw {
        // 外枠。内側の縁が明るい
        return frame * wood * (ex < fw * 0.25 || ey < fw * 0.25 ? 0.8 : 1.0)
    }
    let gw = (2 * hw - 2 * fw) / Double(cols), gh = (y1 - y0 - 2 * fw) / Double(rows)
    // 灯りの窓の桟は、中の光を背にして暗く見える
    let bar = frame * wood * (state == 0 && frame.r > 150 ? 0.34 : 1.0)
    for k in 1..<max(cols, 1) where abs(dx - (-hw + fw + gw * Double(k))) < 0.02 { return bar }
    for k in 1..<max(rows, 1) where abs(ly - (y0 + fw + gh * Double(k))) < 0.02 { return bar }
    let ny = (ly - y0) / (y1 - y0)
    let nx = (dx + hw) / (2 * hw)
    // ガラスの汚れとゆがみ
    let smudge = 0.94 + 0.1 * cloud(u, v, 30, id + 9, 2)
    var g: Color
    switch state {
    case 0:
        // 灯りの窓。中が明るく、縁が少し暗い
        let r = ((nx - 0.5) * (nx - 0.5) + (ny - 0.45) * (ny - 0.45)).squareRoot()
        g = Color(252, 188, 96).mix(Color(222, 140, 64), smooth(0.1, 0.7, r))
        // 横の薄いカーテン、上の飾り布
        let side = min(nx, 1 - nx)
        if side < 0.16 {
            let fold = 0.8 + 0.2 * sin(nx * 80)
            g = Color(240, 218, 172) * fold * (0.9 + 0.1 * (1 - ny))
        } else if ny > 0.9 {
            g = Color(228, 206, 160) * (0.85 + 0.15 * sin(nx * 60))
        }
        // 部屋の奥の暗がり
        g = g * (0.9 + 0.1 * smooth(0.0, 0.5, ny))
    case 1:
        // カーテンを閉めた窓。うっすら灯りが透ける
        let fold = 0.78 + 0.22 * sin(nx * 110 + sin(nx * 23))
        g = Color(214, 190, 140) * fold * (0.82 + 0.18 * ny)
        g = g.mix(Color(230, 160, 80), 0.18)
    default:
        // 暗い窓。夕暮れの空の映り込み
        g = Color(84, 100, 134).mix(Color(40, 48, 68), 1 - ny)
        let streak = sin((nx * 0.8 + ny * 0.5) * 18)
        if streak > 0.85 { g = g * 1.25 }
        // 半分引いたカーテン
        if hash(id, 5, 201) > 0.45 && nx < 0.3 { g = Color(112, 106, 94) * (0.8 + 0.2 * sin(nx * 100)) }
    }
    return g * smudge
}

// 壁の汚れ。窓台の下の雨だれ、地面のはね
func plasterBase(_ base: Color, _ alt: Color, _ u: Double, _ v: Double, _ seed: Int) -> Color {
    var c = base * (0.88 + 0.22 * cloud(u, v, 5, seed, 4))
    c = c.mix(alt, smooth(0.55, 0.75, cloud(u, v, 3, seed + 4, 3)) * 0.6)
    c = c * (0.94 + 0.1 * cloud(u, v, 28, seed + 6, 2))
    let sp = speck(u, v, 1024, seed + 8)
    if sp > 0.93 { c = c * 1.07 } else if sp < 0.07 { c = c * 0.9 }
    // はがれ：下地のれんがが見える
    let peel = smooth(0.7, 0.82, cloud(u, v, 14, seed + 9, 3))
    c = c.mix(base * (0.78 + 0.2 * cloud(u, v, 40, seed + 10, 2)), peel * 0.45)
    return c
}

func facade(_ u: Double, _ v: Double, kind: Int) -> Color {
    let X = u * 6.4, WY = (1 - v) * 6.4
    let s = min(1, Int(WY / 3.2)), ly = WY - Double(s) * 3.2
    let bay = min(1, Int(X / 3.2)), bx = X - Double(bay) * 3.2, dx = bx - 1.6
    let id = bay * 2 + s
    let states: [[Int]] = [[2, 0, 1, 0], [0, 2, 2, 1], [1, 2, 0, 2], [2, 0, 0, 2]]
    let state = states[kind][id]
    switch kind {
    case 0, 1:
        let wall: Color = kind == 0 ? Color(206, 170, 108) : Color(226, 208, 150)
        let alt: Color = kind == 0 ? Color(196, 150, 96) : Color(214, 190, 124)
        let trim: Color = kind == 0 ? Color(232, 224, 204) : Color(206, 190, 150)
        let hw = 0.6, y0 = 0.9, y1 = 2.5
        var c = plasterBase(wall, alt, u, v, 300 + kind * 50)
        // 窓まわりの白い縁取り（kind 0）／雨戸（kind 1）
        let surround = rectD(dx, ly, -hw - 0.14, hw + 0.14, y0 - 0.1, y1 + 0.14)
        if kind == 0 && surround == 0 { c = trim * (0.9 + 0.12 * cloud(u, v, 20, 311, 2)) }
        // 窓台の下の影と雨だれ
        let sillW = hw + 0.08
        if abs(dx) < sillW && ly < y0 - 0.1 && ly > y0 - 0.36 { c = c * (0.76 + 0.24 * smooth(0.0, 0.26, y0 - 0.1 - ly)) }
        let sx = abs(abs(dx) - (hw + 0.03))
        if sx < 0.1 && ly < y0 - 0.1 && ly > y0 - 1.3 {
            let n = noise2(u, v, 160, 12, 312)
            c = c * (1 - 0.3 * smooth(0.45, 0.8, n) * smooth(0.1, 0.0, sx) * smooth(1.3, 0.2, y0 - ly))
        }
        // 地面のはねと汚れ
        if s == 0 { c = mixc(c, Color(98, 84, 72), 0.4 * smooth(0.7, 0.0, ly) * (0.5 + cloud(u, v, 20, 313, 3))) }
        // 階のあいだの帯
        if ly > 2.98 { c = trim * (0.84 + 0.12 * cloud(u, v, 24, 314, 2)) * (ly > 3.17 ? 0.82 : 1.0) }
        else if ly > 2.84 { c = c * (0.8 + 0.2 * smooth(2.84, 2.98, ly)) }
        // 雨戸（kind 1）
        if kind == 1 && abs(dx) > hw + 0.02 && abs(dx) < hw + 0.44 && ly > y0 - 0.02 && ly < y1 + 0.02 {
            let slat = frac((ly - y0) / 0.045)
            var sh = Color(66, 96, 76) * (0.84 + 0.2 * noise2(u, v, 12, 300, 315))
            sh = sh * (slat < 0.15 ? 0.6 : 1.0)
            if abs(abs(dx) - hw - 0.23) > 0.2 { sh = sh * 0.7 }
            c = sh
        }
        // 窓台：石
        if abs(dx) < sillW && ly > y0 - 0.1 && ly <= y0 { c = Color(176, 172, 164) * (0.85 + 0.2 * cloud(u, v, 30, 316, 2)) * (ly > y0 - 0.025 ? 1.1 : 0.85) }
        let frame = kind == 0 ? Color(226, 222, 210) : Color(86, 56, 40)
        if let w = windowAt(dx, ly, hw: hw, y0: y0, y1: y1, frame: frame, fw: 0.07, cols: 2, rows: 3, state: state, id: id + kind * 9, u: u, v: v) { return w }
        // 窓のまわりの影（壁の厚み）
        let nearWin = rectD(dx, ly, -hw, hw, y0, y1)
        if nearWin < 0.035 { c = c * (0.62 + 0.38 * smooth(0, 0.035, nearWin)) }
        return grime(c, u, v, 317, 0.05)
    case 2:
        // 木組み（Fachwerk）。#87：柱 10〜18 cm、赤い梁と白い壁
        let hw = 0.6, y0 = 0.96, y1 = 2.56
        let mx = min(bx, 3.2 - bx)
        var beam = rectD(bx, ly, -1, 0.08, -1, 4)
        beam = min(beam, rectD(bx, ly, 3.12, 4, -1, 4))
        beam = min(beam, rectD(bx, ly, -1, 4, -1, 0.16))
        beam = min(beam, rectD(bx, ly, -1, 4, 3.04, 4))
        beam = min(beam, rectD(dx, ly, 0.64, 0.78, 0.16, 3.04))
        beam = min(beam, rectD(dx, ly, -0.78, -0.64, 0.16, 3.04))
        beam = min(beam, rectD(bx, ly, -1, 4, 0.82, 0.96))
        beam = min(beam, rectD(bx, ly, -1, 4, 2.56, 2.68))
        // 筋交い
        beam = min(beam, segD(mx, ly, 0.08, 0.16, 0.8, 0.82) - 0.05)
        beam = min(beam, segD(mx, ly, 0.08, 2.68, 0.8, 3.04) - 0.05)
        beam = max(0, beam)
        var c: Color
        if beam == 0 {
            // 梁：赤。木目は長いほうに沿う（ここでは縦横どちらも近似）
            let grain = noise2(u, v, 140, 8, 321) * 0.5 + noise2(u, v, 8, 140, 322) * 0.5
            c = Color(106, 46, 38).mix(Color(76, 34, 30), hash(Int(u * 8), s, 323))
            c = c * (0.82 + grain * 0.36)
            // 風化と割れ
            c = c * (0.9 + 0.2 * cloud(u, v, 20, 324, 3))
            // 木釘
            for (px, py) in [(0.04, 0.08), (0.04, 3.12), (0.71, 0.89), (0.71, 2.62), (0.71, 0.16 + 0.8)] {
                let r = ((mx - px) * (mx - px) + (ly - py) * (ly - py)).squareRoot()
                if r < 0.012 { c = c * 0.55 } else if r < 0.017 { c = c * 1.15 }
            }
        } else {
            // 白い漆喰の壁。梁に近いほどくぼんで暗い
            c = plasterBase(Color(228, 222, 206), Color(214, 204, 182), u, v, 330)
            c = c * (0.7 + 0.3 * smooth(0, 0.05, beam))
            // 梁から赤いしみが流れる
            let drip = noise2(u, v, 130, 10, 331)
            c = mixc(c, Color(150, 100, 84), 0.2 * smooth(0.6, 0.85, drip) * smooth(0.25, 0, beam))
            if s == 0 { c = mixc(c, Color(98, 84, 72), 0.4 * smooth(0.7, 0.0, ly) * (0.5 + cloud(u, v, 20, 332, 3))) }
        }
        if let w = windowAt(dx, ly, hw: hw, y0: y0, y1: y1, frame: Color(206, 198, 180), fw: 0.07, cols: 2, rows: 3, state: state, id: id + 30, u: u, v: v) { return w }
        return grime(c, u, v, 333, 0.05)
    default:
        // 市庁舎。#85：ベージュ〜黄土の漆喰と石。石の角（隅石）、窓まわりの石枠、階のあいだの石の帯
        let hw = 0.6, y0 = 0.8, y1 = 2.7
        let stone = Color(196, 174, 136)
        var c = plasterBase(Color(214, 192, 148), Color(200, 174, 128), u, v, 340)
        func stoneColor(_ i: Int, _ a: Double, _ b: Double) -> Color {
            var s = stone * (0.88 + 0.24 * hash(i, 1, 341))
            s = s * (0.9 + 0.2 * cloud(u, v, 30, 342, 2))
            if a < 0.006 || b < 0.006 { s = s * 0.55 }
            return s
        }
        // 縦の石の帯（隅石）。X が 6.4 m ごとに現れる
        let qx = min(X, 6.4 - X)
        if qx < 0.34 {
            let blocks = [0.46, 0.3, 0.38, 0.28]
            var total = 0.0
            for b in blocks { total += b }
            let yy = ly.truncatingRemainder(dividingBy: total)
            var acc = 0.0, bi = 0
            for (i, b) in blocks.enumerated() { if yy >= acc && yy < acc + b { bi = i; break }; acc += b }
            let off = yy - acc
            let wExtra = bi % 2 == 0 ? 0.34 : 0.26
            if qx < wExtra { c = stoneColor(bi + s * 5, min(off, blocks[bi] - off), wExtra - qx) }
        }
        // 窓の石枠
        let fr = 0.17
        let sd = rectD(dx, ly, -hw - fr, hw + fr, y0 - 0.12, y1 + fr)
        if sd == 0 {
            let jam = abs(dx) > hw
            let n = Int(ly / 0.34)
            var blk = stoneColor(n + (jam ? 0 : 7), 1, 1)
            if jam { let m = ly.truncatingRemainder(dividingBy: 0.34); if m < 0.006 { blk = blk * 0.55 } }
            // 要石
            if ly > y1 && abs(dx) < 0.13 { blk = blk * 1.08 }
            c = blk
        }
        // 窓台の下の影
        if abs(dx) < hw + fr && ly < y0 - 0.12 && ly > y0 - 0.4 { c = c * (0.75 + 0.25 * smooth(0, 0.28, y0 - 0.12 - ly)) }
        // 階のあいだの石の帯
        if ly > 3.04 { c = stoneColor(s, 1, 1) * (ly > 3.17 ? 0.8 : 1) }
        else if ly > 2.9 { c = c * (0.78 + 0.22 * smooth(2.9, 3.04, ly)) }
        if s == 0 { c = mixc(c, Color(98, 84, 72), 0.3 * smooth(0.6, 0, ly) * (0.5 + cloud(u, v, 20, 343, 3))) }
        let frame = Color(64, 46, 36)
        if let w = windowAt(dx, ly, hw: hw, y0: y0, y1: y1, frame: frame, fw: 0.06, cols: 2, rows: 4, state: state, id: id + 60, u: u, v: v) { return w }
        let nearWin = rectD(dx, ly, -hw, hw, y0, y1)
        if nearWin < 0.03 { c = c * (0.6 + 0.4 * smooth(0, 0.03, nearWin)) }
        return grime(c, u, v, 344, 0.06)
    }
}
// 柱廊と通り抜けの天井、口の天井の漆喰（窓のない、少しくすんだ白。すすと雨じみ）。資料なし
tile("xm_plaster", 512, 3.2, bump: 0.3) { u, v, _ in
    var c = Color(214, 204, 184)
    c = c * (0.9 + 0.12 * cloud(u, v, 4, 901, 4))
    c = c * (0.97 + 0.05 * noise(u, v, 128, 902))
    c = c.mix(Color(150, 140, 124), 0.25 * smooth(0.55, 0.85, cloud(u, v, 3, 903, 3)))
    return c
}
tile("xm_facade_a", 1024, 6.4, bump: 0.5) { u, v, _ in facade(u, v, kind: 0) }
tile("xm_facade_b", 1024, 6.4, bump: 0.5) { u, v, _ in facade(u, v, kind: 1) }
tile("xm_facade_c", 1024, 6.4, bump: 0.6) { u, v, _ in facade(u, v, kind: 2) }
tile("xm_rathaus", 1024, 6.4, bump: 0.6) { u, v, _ in facade(u, v, kind: 3) }

// ---- もみの枝 ----
// 枝（背骨）に沿って、左右に針葉を斜めに生やす。1 枚ずつ 9 回ずらして描き、つながる絵にする
func firBranches(_ s: CGFloat, _ seed: Int, count: Int, dark: Color, mid: Color, light: Color, length: ClosedRange<Double>, needle: Double) {
    var r = RNG(seed)
    for _ in 0..<count {
        let x0 = r.range(0, Double(s)), y0 = r.range(0, Double(s))
        let ang = r.range(0, 6.2832)
        let len = r.range(length.lowerBound, length.upperBound) * Double(s)
        let bend = r.range(-0.35, 0.35)
        let steps = 52
        let tone = r.next()
        var pts: [(Double, Double, Double)] = []
        for i in 0...steps {
            let t = Double(i) / Double(steps)
            let a = ang + bend * t
            let px = x0 + cos(a) * len * t, py = y0 + sin(a) * len * t
            pts.append((px, py, a))
        }
        var seeds: [[Double]] = []
        for (i, p) in pts.enumerated() where i > 2 {
            let t = Double(i) / Double(steps)
            for side in [-1.0, 1.0] {
                for _ in 0..<2 {
                    let a = p.2 + side * r.range(0.7, 1.15)
                    let l = needle * Double(s) * (1.05 - 0.6 * t) * r.range(0.7, 1.15)
                    seeds.append([p.0, p.1, a, l, r.next(), side])
                }
            }
        }
        wrapped(s) {
            stroke(Color(58, 42, 30), pts.map { (CGFloat($0.0), CGFloat($0.1)) }, s * 0.006)
            for n in seeds {
                let (px, py, a, l, c) = (n[0], n[1], n[2], n[3], n[4])
                var col = dark.mix(mid, c)
                if c > 0.8 { col = mid.mix(light, (c - 0.8) * 5) }
                col = col * (0.92 + 0.16 * tone)
                stroke(col, [(CGFloat(px), CGFloat(py)), (CGFloat(px + cos(a) * l), CGFloat(py + sin(a) * l))], s * 0.0042)
            }
        }
    }
}

// もみの枝。#57 #58：鉢植えと屋台の飾り。濃い緑の針葉、色は RAL 6000 番台。1.2 m 四方
func tileDraw(_ name: String, _ size: Int, _ meters: Double, bump: Double, draw: @escaping (CGFloat) -> Void, pixel: @escaping (Double, Double, Color) -> Color) {
    texture(name, size, draw: draw, pixel: pixel)
    mat(name, size, meters: meters, bump: bump)
}

let firDark = Color(18, 48, 30), firMid = Color(34, 82, 48), firLight = Color(60, 116, 70)
func firPixel(_ u: Double, _ v: Double, _ c: Color, _ seed: Int) -> Color {
    var o = c * (0.78 + 0.4 * cloud(u, v, 6, seed, 3))
    // 針葉のあいだの暗がり
    if c.r + c.g + c.b < 70 { o = o * 0.7 }
    return o * (0.94 + 0.12 * speck(u, v, 512, seed + 1))
}
tileDraw("xm_fir", 512, 1.2, bump: 1.0, draw: { s in
    fill(Color(20, 44, 30), 0, 0, s, s)
    firBranches(s, 1101, count: 34, dark: firDark, mid: firMid, light: firLight, length: 0.45...0.8, needle: 0.075)
    firBranches(s, 1102, count: 18, dark: firMid, mid: firLight, light: Color(84, 138, 86), length: 0.4...0.7, needle: 0.07)
}) { u, v, c in firPixel(u, v, c, 1103) }

// 大きなツリーの枝。#97 #98 #99：赤と金の玉（径 6〜10 cm）、電球色（2700 K 前後）の小さな灯りの鎖。1.6 m 四方
tileDraw("xm_tree", 512, 1.6, bump: 0.9, draw: { s in
    let k = s / 1.6
    fill(Color(20, 44, 30), 0, 0, s, s)
    firBranches(s, 1201, count: 40, dark: firDark, mid: firMid, light: firLight, length: 0.4...0.75, needle: 0.07)
    firBranches(s, 1202, count: 22, dark: firMid, mid: firLight, light: Color(80, 134, 84), length: 0.4...0.7, needle: 0.065)
    // 灯りの鎖：4 本。電線は暗く、電球は 10 cm おき
    for strand in 0..<4 {
        let base = (Double(strand) + 0.5) * 0.4
        var pts: [(CGFloat, CGFloat)] = []
        for i in 0...64 {
            let x = Double(i) / 64 * 1.6
            pts.append((CGFloat(x) * k, CGFloat(base + 0.07 * sin(x / 1.6 * 6.2832 * 2 + Double(strand))) * k))
        }
        wrapped(s) { stroke(Color(24, 40, 28), pts, 1.4) }
        for i in 0..<16 {
            let x = (Double(i) + 0.5) * 0.1
            let y = base + 0.07 * sin(x / 1.6 * 6.2832 * 2 + Double(strand))
            wrapped(s) {
                D(Color(120, 90, 40), x, y, 0.024, 0.024, k)
                D(Color(255, 232, 170), x, y, 0.011, 0.011, k)
            }
        }
    }
    // 玉
    var r = RNG(1210)
    for i in 0..<20 {
        let x = r.range(0, 1.6), y = r.range(0, 1.6)
        let rad = r.range(0.032, 0.05)
        let gold = i % 3 == 0
        let base = gold ? Color(206, 160, 56) : Color(168, 26, 30)
        wrapped(s) {
            D(Color(30, 18, 14), x + 0.006, y - 0.006, rad, rad, k)
            D(base * 0.7, x, y, rad, rad, k)
            D(base, x - rad * 0.12, y + rad * 0.12, rad * 0.86, rad * 0.86, k)
            D(base.mix(Color(255, 240, 220), 0.55), x - rad * 0.35, y + rad * 0.38, rad * 0.26, rad * 0.2, k)
            D(Color(150, 128, 70), x, y + rad * 1.08, rad * 0.22, rad * 0.14, k)
        }
    }
}) { u, v, c in
    // 灯りが明るいところは、そのまま残す
    let lit = c.r > 200 && c.g > 190
    var o = firPixel(u, v, c, 1203)
    if c.r > 120 && c.r > c.g * 1.6 && c.b < 70 { o = c * (0.85 + 0.2 * speck(u, v, 512, 1204)) }
    else if c.r > 120 && c.g > 90 && c.b < 90 && c.r > c.b * 2 { o = c * (0.9 + 0.15 * speck(u, v, 512, 1204)) }
    return lit ? c : o
}

// ---- 路面電車 ----
// 7.2 m 四方。絵の下半分（床から 3.6 m）が車体の側面。扉 1 組、窓 4 枚。#101 #102 #103：幅 2.3〜2.65 m、高さ 3.65 m、アルミ車体、2 枚折戸。
// 色は実在の会社の塗装ではなく、白に近い灰色の車体と青の帯、濃い灰色の裾（資料なし）
tile("xm_tram", 1024, 7.2, bump: 0.4) { u, v, _ in
    let X = u * 7.2, Y = (1 - v) * 7.2
    let body = Color(218, 222, 222), stripe = Color(34, 76, 128), skirt = Color(62, 66, 70), rim = Color(168, 172, 174)
    var c = body * (0.94 + 0.08 * cloud(u, v, 6, 1301, 3))
    // 扉
    let doorL = 2.9, doorR = 4.3
    let inDoor = X > doorL && X < doorR && Y > 0.3 && Y < 2.85
    // 窓の帯 1.0〜2.5 m
    let wx = [(0.2, 1.4), (1.55, 2.75), (4.45, 5.65), (5.8, 7.0)]
    var win = false
    for (a, b) in wx where X > a && X < b && Y > 1.0 && Y < 2.5 { win = true }
    if Y < 0.12 { c = Color(26, 26, 28) }
    else if Y < 0.82 { c = skirt * (0.9 + 0.2 * cloud(u, v, 40, 1302, 2)) }
    else if Y < 1.0 { c = stripe * (0.92 + 0.14 * cloud(u, v, 30, 1303, 2)) }
    if Y > 3.46 { c = rim * (Y > 3.56 ? 0.8 : 1.0) }
    // 窓の下と上の細い線
    if win {
        // 室内灯が点いた窓。手すりと座席の背
        let ny = (Y - 1.0) / 1.5
        var g = Color(212, 196, 150).mix(Color(150, 140, 118), smooth(0.2, 1.0, 1 - ny))
        for (a, _) in wx where X > a && X < a + 1.4 {
            let lx = X - a
            if abs(lx - 0.35) < 0.012 || abs(lx - 0.95) < 0.012 { g = Color(60, 58, 54) }
            if Y < 1.5 && hash(Int(lx / 0.3), Int(a * 7), 1304) > 0.35 { g = g * 0.62 }
            if Y > 1.4 && Y < 1.7 && hash(Int(lx / 0.45), Int(a * 5), 1305) > 0.6 && lx > 0.1 && lx < 1.3 { g = g * 0.55 }
        }
        g = g.mix(Color(150, 170, 200), 0.1 * smooth(0.6, 1.0, sin((X * 1.3 + Y * 0.9) * 6.0)))
        c = g
        // 窓枠
        for (a, b) in wx where X > a && X < b {
            if min(X - a, b - X) < 0.03 || min(Y - 1.0, 2.5 - Y) < 0.03 { c = Color(34, 36, 38) }
        }
    }
    if inDoor {
        let mid = (doorL + doorR) / 2
        c = Color(48, 52, 56)
        let ex = min(X - doorL, doorR - X), ey = min(Y - 0.3, 2.85 - Y)
        if X > doorL + 0.06 && X < doorR - 0.06 && Y > 0.78 && Y < 2.78 && abs(X - mid) > 0.02 {
            let ny = (Y - 0.78) / 2.0
            c = Color(214, 198, 152).mix(Color(150, 140, 118), smooth(0.2, 1.0, 1 - ny))
            // 床の反射が窓の下に
        }
        if abs(X - mid) < 0.02 { c = Color(28, 30, 32) }
        if ex < 0.03 { c = Color(228, 190, 30) * (0.9 + 0.1 * hash(Int(Y * 40), 0, 1306)) }
        _ = ey
        // 扉の下の端
        if Y < 0.78 { c = body * 0.9 }
        if Y < 0.78 && Y > 0.3 && (abs(X - mid) < 0.02 || ex < 0.06) { c = Color(40, 44, 48) }
        // 開閉ボタン
        if ((X - 4.42) * (X - 4.42) + (Y - 1.3) * (Y - 1.3)).squareRoot() < 0.04 { c = Color(70, 200, 90) }
    }
    // 裾の継ぎ目
    if Y < 0.82 && !inDoor && X.truncatingRemainder(dividingBy: 1.2) < 0.012 { c = c * 0.5 }
    // 車体の縦の継ぎ目と点検ふた
    if Y > 1.0 && Y < 3.46 && !win && !inDoor {
        let sx = X.truncatingRemainder(dividingBy: 1.8)
        if sx < 0.005 { c = c * 0.78 }
    }
    // 冬の汚れ：下ほど融雪剤と泥のしぶきで白く汚れる。屋根の縁からの汚れ筋
    let splash = smooth(1.2, 0.0, Y) * (0.5 + 0.7 * cloud(u, v, 24, 1307, 3))
    c = mixc(c, Color(168, 160, 148), 0.55 * splash)
    let drip = smooth(0.6, 0.85, noise2(u, v, 160, 3, 1308))
    c = c * (1 - 0.12 * drip * smooth(3.5, 2.2, Y))
    if Y > 3.6 { c = rim }
    return c
}

// 濃い灰色（RAL 7016）の塗装した金属。#111：待合所・街灯・ステージの枠。1 m 四方
tile("xm_steel", 256, 1.0, bump: 0.3) { u, v, _ in
    var c = Color(58, 64, 68) * (0.9 + 0.2 * cloud(u, v, 5, 1401, 3))
    c = brushed(c, u, v, 256, 1402, horizontal: false, amount: 0.05)
    let sp = speck(u, v, 256, 1403)
    if sp > 0.97 { c = c * 1.5 } else if sp < 0.03 { c = c * 0.7 }
    // 角のこすれ・小さなさび
    if cloud(u, v, 18, 1404, 2) > 0.74 { c = c.mix(Color(96, 66, 50), 0.4) }
    return c
}

// 回転木馬の天蓋と囲い。#94：つやのあるパステル塗りと金の縁。1.2 m 四方に、幅 15 cm の縞が 8 本
tile("xm_carousel", 512, 1.2, bump: 0.3) { u, v, _ in
    let X = u * 1.2, Y = (1 - v) * 1.2
    let stripe = Int(X / 0.15) % 4
    let cols = [Color(228, 150, 162), Color(240, 226, 196), Color(150, 204, 184), Color(240, 226, 196)]
    var c = cols[stripe] * (0.94 + 0.08 * cloud(u, v, 6, 1501, 3))
    // つや：縞の中ほどが明るい
    let fx = X / 0.15 - floor(X / 0.15)
    c = c * (0.94 + 0.12 * sin(fx * 3.14159))
    // 金の縁と細い赤の線
    let yb = Y.truncatingRemainder(dividingBy: 0.6)
    let gold = Color(214, 168, 70) * (0.92 + 0.12 * cloud(u, v, 60, 1502, 2))
    if yb < 0.05 { c = gold } else if yb < 0.062 || (yb > 0.05 && yb < 0.0) { c = Color(138, 36, 44) }
    if yb > 0.588 { c = Color(138, 36, 44) }
    // 縞の中の金のひし形
    let dxm = abs(fx - 0.5) * 0.15, dym = abs(yb - 0.3)
    if dxm + dym < 0.034 && stripe % 2 == 0 { c = gold * 0.95 }
    // 塗装のはがれ：下の木が見える
    let chip = cloud(u, v, 40, 1503, 2)
    if chip > 0.88 { c = c.mix(Color(120, 86, 60), smooth(0.88, 0.9, chip) * 0.6) }
    return c
}

// ステージの奥の幕。深い赤のビロード。縦のひだ。1.6 m 四方
tile("xm_curtain", 256, 1.6, bump: 0.6) { u, v, _ in
    let warp = 0.06 * sin(v * 6.2832 * 2 + u * 6.2832) + 0.03 * sin(v * 6.2832 * 5)
    let f = 0.5 + 0.5 * sin((u * 9 + warp + 0.2 * noise2(u, v, 9, 4, 1601)) * 6.2832)
    var c = Color(52, 6, 14).mix(Color(150, 22, 34), pow(f, 1.4))
    // ビロードの光沢：ひだの山が薄く光る
    c = c.mix(Color(196, 70, 70), 0.3 * pow(f, 8))
    c = c * (0.9 + 0.2 * cloud(u, v, 4, 1602, 3))
    return c * (0.95 + 0.08 * speck(u, v, 256, 1603))
}

// 薪の山の木口。丸い年輪が並ぶ。径 12〜14 cm（資料なし）。1.2 m 四方に 8 列 × 10 段
tile("xm_firewood", 512, 1.2, bump: 1.4) { u, v, _ in
    let X = u * 1.2, Y = v * 1.2
    let row0 = Int(floor(Y / 0.12))
    var best = (d: 9.0, i: 0, j: 0, cx: 0.0, cy: 0.0, r: 0.0)
    for j in (row0 - 1)...(row0 + 1) {
        let off = ((j % 2) + 2) % 2 == 0 ? 0.0 : 0.075
        let i0 = Int(floor((X - off) / 0.15))
        for i in (i0 - 1)...(i0 + 1) {
            let wi = ((i % 8) + 8) % 8, wj = ((j % 10) + 10) % 10
            let cx = off + (Double(i) + 0.5) * 0.15 + (hash(wi, wj, 1701) - 0.5) * 0.02
            let cy = (Double(j) + 0.5) * 0.12 + (hash(wi, wj, 1702) - 0.5) * 0.016
            let r = 0.064 + 0.014 * hash(wi, wj, 1703)
            let d = ((X - cx) * (X - cx) + (Y - cy) * (Y - cy)).squareRoot() - r
            if d < best.d { best = (d, wi, wj, cx, cy, r) }
        }
    }
    let wi = best.i, wj = best.j
    if best.d > 0 { return Color(34, 26, 20) * (0.6 + 0.6 * cloud(u, v, 30, 1704, 2)) * (0.5 + 0.5 * smooth(0.0, 0.03, -best.d)) }
    let dx = X - best.cx, dy = Y - best.cy
    let rad = (dx * dx + dy * dy).squareRoot()
    let rn = rad / best.r
    let id = hash(wi, wj, 1705)
    // 樹皮の輪、年輪の線、中心の色
    if rn > 0.86 { return Color(92, 72, 56) * (0.7 + 0.5 * hash(Int(u * 512), Int(v * 512), 1706)) }
    var c = Color(214, 178, 128).mix(Color(190, 148, 98), id)
    let rings = 0.5 + 0.5 * sin(rad * 220 + id * 20 + 3 * noise2(u, v, 40, 40, 1707))
    c = c * (0.82 + 0.18 * rings)
    c = c.mix(Color(160, 110, 68), smooth(0.3, 0.0, rn) * 0.5)
    // 放射状の割れ
    let theta = atan2(dy, dx)
    let crack = abs(sin(theta * 2.5 + id * 30))
    if crack < 0.04 && rn > 0.12 && rn < 0.8 && id > 0.4 { c = c * 0.45 }
    // 木口の縁が暗い
    c = c * (0.86 + 0.14 * smooth(1.0, 0.7, rn))
    return c * (0.94 + 0.12 * hash(Int(u * 512), Int(v * 512), 1708))
}

// 木の樽。オーク材の板（幅約 7.7 cm）に鉄の箍（たが）。1 m 四方、箍は 0.1 / 0.3 / 0.68 / 0.88 m の高さ（資料なし）
tile("xm_barrel", 512, 1.0, bump: 0.8) { u, v, _ in
    let X = u, Y = 1 - v
    let stave = Int(floor(X * 13)), fx = X * 13 - floor(X * 13)
    let id = hash(stave, 0, 1801)
    var c = Color(150, 106, 66).mix(Color(120, 82, 52), id)
    let grain = noise2(u, v, 13 * 9, 4, 1802 + stave)
    c = c * (0.84 + grain * 0.28)
    c = c * (0.94 + 0.12 * cloud(u, v, 5, 1803, 3))
    c = c * (0.86 + 0.14 * smooth(0, 0.18, min(fx, 1 - fx)))
    if min(fx, 1 - fx) / 13 < 0.0011 { c = Color(30, 20, 14) }
    for (y0, y1) in [(0.085, 0.125), (0.28, 0.32), (0.66, 0.70), (0.865, 0.905)] where Y > y0 && Y < y1 {
        var h = Color(52, 54, 58) * (0.85 + 0.3 * cloud(u, v, 40, 1804, 2))
        if Y < y0 + 0.006 { h = h * 1.5 }
        if Y > y1 - 0.008 { h = h * 0.6 }
        if cloud(u, v, 14, 1805, 3) > 0.72 { h = h.mix(Color(110, 66, 40), 0.6) }
        c = h
    }
    // 箍の下の暗さと濡れ跡
    c = c * (1 - 0.1 * smooth(0.6, 0.9, noise2(u, v, 60, 4, 1806)))
    return c
}


// 広告塔の貼り紙。#114 #115：A1 以上の紙をのりで重ねて貼る。字は催しの告知として自然な、短いドイツ語だけ。細かい字は薄い帯にする。2.4 m 四方
let posterWords = ["KONZERT", "THEATER", "ADVENT", "WEIHNACHTSMARKT", "ZIRKUS", "KINO", "FLOHMARKT", "LESUNG", "STADTHALLE", "BALLETT", "EINTRITT FREI", "NEUJAHR"]
let posterDates = ["ab 25. November", "Sa 14. Dezember, 19 Uhr", "Eintritt frei", "bis 23. Dezember", "So 15 Uhr", "Karten an der Abendkasse", "jeden Freitag", "Fr 20 Uhr"]
let posterFonts = ["Georgia-Bold", "Futura-Bold", "DINCondensed-Bold", "Baskerville-Bold", "Rockwell-Bold", "Impact", "Didot-Bold"]
tileDraw("xm_poster", 1024, 2.4, bump: 0.5, draw: { s in
    let k = s / 2.4
    fill(Color(210, 202, 184), 0, 0, s, s)
    var r = RNG(1901)
    let papers: [(Color, Color)] = [
        (Color(226, 220, 204), Color(30, 28, 28)), (Color(28, 38, 70), Color(238, 232, 214)), (Color(176, 42, 38), Color(240, 232, 214)),
        (Color(230, 196, 76), Color(30, 26, 22)), (Color(176, 198, 212), Color(28, 40, 60)), (Color(236, 232, 224), Color(160, 30, 34)),
        (Color(46, 82, 70), Color(240, 232, 210)), (Color(222, 150, 90), Color(36, 26, 22)),
    ]
    for _ in 0..<40 {
        let big = r.next() > 0.55
        var w = big ? 0.841 : 0.594, h = big ? 1.189 : 0.841
        if r.next() > 0.8 { swap(&w, &h) }
        let x = r.range(-0.2, 2.4), y = r.range(-0.2, 2.4)
        let (paper, ink) = papers[Int(r.range(0, Double(papers.count)))]
        let word = posterWords[Int(r.range(0, Double(posterWords.count)))]
        let date = posterDates[Int(r.range(0, Double(posterDates.count)))]
        let font = posterFonts[Int(r.range(0, Double(posterFonts.count)))]
        let layout = Int(r.range(0, 3))
        let picture = r.next() > 0.45
        let hue = r.next()
        let lines = Int(r.range(3, 8))
        let lineSeeds = (0..<8).map { _ in r.range(0.4, 0.9) }
        let tilt = r.range(-0.012, 0.012)
        wrapped(s) {
            let ctx = NSGraphicsContext.current!.cgContext
            ctx.saveGState()
            ctx.translateBy(x: CGFloat(x + w / 2) * k, y: CGFloat(y + h / 2) * k)
            ctx.rotate(by: CGFloat(tilt))
            ctx.translateBy(x: -CGFloat(w / 2) * k, y: -CGFloat(h / 2) * k)
            // 紙。まわりに少し影
            R(Color(60, 52, 44), -0.004, -0.006, w + 0.008, h + 0.008, k)
            R(paper, 0, 0, w, h, k)
            // 絵（写真の代わりのぼかした色の面）
            var top = h - 0.1
            if picture {
                let ph = h * (layout == 1 ? 0.5 : 0.4)
                let a = Color(60 + 160 * hue, 90 + 60 * (1 - hue), 70 + 100 * hue), b = Color(20, 24, 40)
                G(a, b, 0.05 * w, h - 0.05 * w - ph, w * 0.9, ph, CGFloat(60 + 200 * hue), k)
                D(paper.mix(a, 0.5), w * (0.3 + 0.4 * hue), h - 0.05 * w - ph * 0.55, w * 0.16, w * 0.16, k)
                top = h - 0.05 * w - ph - 0.05
            }
            // 見出し
            let size = w * (word.count > 10 ? 0.2 : 0.3)
            T(word, size, ink, w / 2, top - size * 0.45, k, font: font, fit: w * 0.88)
            // 日付
            T(date, w * 0.07, ink, w / 2, top - size * 1.1, k, font: "HelveticaNeue-Bold", fit: w * 0.86)
            // 細かい字（薄い帯）
            var yy = top - size * 1.5
            for j in 0..<lines where yy > 0.06 {
                R(ink.mix(paper, 0.45), w * 0.08, yy, w * 0.84 * lineSeeds[j], 0.008, k)
                yy -= 0.024
            }
            // 丸まった角
            if hue > 0.8 {
                let tri: [(Double, Double)] = [(w, h), (w - 0.1, h), (w, h - 0.1)]
                L(Color(232, 228, 216), tri + [tri[0]], 0.004, k)
                R(Color(232, 228, 216), w - 0.05, h - 0.05, 0.05, 0.05, k)
            }
            ctx.restoreGState()
        }
    }
}) { u, v, c in
    // 紙のしわ・気泡、日焼け、雨だれ
    let wrinkle = noise2(u, v, 14, 14, 1902) - 0.5
    var o = c * (1 + 0.28 * wrinkle)
    let crease = abs(sin((u * 5 + v * 2 + 0.25 * noise2(u, v, 6, 6, 1903)) * 6.2832))
    if crease < 0.03 { o = o * 1.12 }
    let fade = smooth(0.55, 0.8, cloud(u, v, 3, 1904, 3))
    o = o.mix(Color(150, 146, 136), 0.22 * fade)
    let drip = smooth(0.62, 0.9, noise2(u, v, 120, 4, 1905))
    o = o * (1 - 0.18 * drip * (0.3 + 0.7 * v))
    return o * (0.95 + 0.1 * speck(u, v, 1024, 1906))
}

// ---- 1 面に貼る絵 ----
func woodTone(_ x: Double, _ y: Double, _ u: Double, _ v: Double, _ base: Color, _ seed: Int, along: Bool) -> Color {
    let g = along ? noise2(u, v, 5, 70, seed) : noise2(u, v, 70, 5, seed)
    return base * (0.86 + 0.28 * g) * (0.94 + 0.1 * cloud(u, v, 6, seed + 1, 3))
}

// グリューワインの屋台の黒板。0.9 × 0.7 m。#64 #65 #66 #72：Glühwein 4,50 €、mit Schuss（1 € 増し）、Kinderpunsch、Feuerzangenbowle 5 €、Tassenpfand 2,50 €
// 描く色の意味：R = 白いチョーク、G = 黄のチョーク、B = 木の枠
sheet("xm_menu_gluehwein", 0.9, 0.7, 512, back: Color(0, 0, 0), bump: 0.1, draw: { k in
    let white = Color(255, 0, 0), yellow = Color(0, 255, 0), frame = Color(0, 0, 255)
    let fw = 0.05
    R(frame, 0, 0, 0.9, fw, k); R(frame, 0, 0.7 - fw, 0.9, fw, k); R(frame, 0, 0, fw, 0.7, k); R(frame, 0.9 - fw, 0, fw, 0.7, k)
    T("Glühwein", 0.1, white, 0.45, 0.55, k, font: "Chalkduster", fit: 0.6)
    L(white, [(0.2, 0.485), (0.34, 0.478), (0.5, 0.488), (0.7, 0.48)], 0.006, k)
    let items: [(String, String)] = [("Glühwein", "4,50 €"), ("mit Schuss", "5,50 €"), ("Kinderpunsch", "3,50 €"), ("Feuerzangenbowle", "5,00 €")]
    for (i, item) in items.enumerated() {
        let y = 0.41 - Double(i) * 0.08
        T(item.0, 0.052, white, 0.11, y, k, font: "ChalkboardSE-Bold", anchor: 0, fit: 0.42)
        T(item.1, 0.052, yellow, 0.79, y, k, font: "ChalkboardSE-Bold", anchor: 1)
        // 点の線
        for j in 0..<12 { D(white, 0.44 + Double(j) * 0.02 + 0.06, y - 0.012, 0.0022, 0.0022, k) }
    }
    L(white, [(0.12, 0.108), (0.78, 0.112)], 0.004, k)
    T("Pfand 2,50 €", 0.042, yellow, 0.45, 0.075, k, font: "ChalkboardSE-Bold", fit: 0.5)
    // 小さな星
    for (x, y) in [(0.12, 0.555), (0.78, 0.555)] {
        L(white, [(x - 0.022, y), (x + 0.022, y)], 0.004, k); L(white, [(x, y - 0.022), (x, y + 0.022)], 0.004, k)
        L(white, [(x - 0.015, y - 0.015), (x + 0.015, y + 0.015)], 0.003, k); L(white, [(x - 0.015, y + 0.015), (x + 0.015, y - 0.015)], 0.003, k)
    }
}) { u, v, c in
    let X = u * 0.9, Y = (1 - v) * 0.7
    if c.b > 128 {
        // 木の枠。上下は横の木目、左右は縦の木目。角は斜めに合わせる
        let inX = min(X, 0.9 - X), inY = min(Y, 0.7 - Y)
        var w = woodTone(X, Y, u, v, Color(124, 88, 58), 2101, along: inY < inX)
        if abs(inX - inY) < 0.0012 { w = w * 0.45 }
        if min(inX, inY) > 0.044 { w = w * 1.12 } else if min(inX, inY) < 0.003 { w = w * 0.7 }
        for (nx, ny) in [(0.025, 0.025), (0.875, 0.025), (0.025, 0.675), (0.875, 0.675)] where ((X - nx) * (X - nx) + (Y - ny) * (Y - ny)).squareRoot() < 0.005 { w = Color(50, 48, 46) }
        return w
    }
    // 黒板。消した跡が薄く白い
    var board = Color(36, 42, 40) * (0.92 + 0.1 * cloud(u, v, 24, 2102, 2))
    let wipe = smooth(0.5, 0.78, cloud(u, v, 3, 2103, 4))
    board = board.mix(Color(112, 118, 114), 0.3 * wipe * (0.5 + 0.5 * noise2(u, v, 3, 20, 2104)))
    // チョーク：粉がかすれる
    let grain = 0.4 + 0.6 * speck(u, v, 640, 2105) * (0.6 + 0.6 * cloud(u, v, 60, 2106, 2))
    let white = clamp01(c.r / 255 * grain * 1.2), yellow = clamp01(c.g / 255 * grain * 1.2)
    board = board.mix(Color(238, 238, 228), white * 0.95)
    board = board.mix(Color(240, 214, 130), yellow * 0.95)
    return board
}

// 屋台の店名の板。1.2 × 0.4 m（正方形 3 枚）。彫った木に絵の具。品名だけ。#62 #60：切妻の板（Giebeltafel）に載せる品名、書体は手描きの看板風
// R = 絵の具、B = 彫りの影
func shopBoard(_ name: String, wood: Color, paint: Color, seed: Int, lines: [(String, Double, Double, String)]) {
    sheet(name, 1.2, 0.4, 512, tiles: 3, back: Color(0, 0, 0), bump: 0.6, draw: { k in
        let carve = Color(0, 0, 255), ink = Color(255, 0, 0)
        for pass in 0..<2 {
            let c = pass == 0 ? carve : ink
            let d = pass == 0 ? 0.004 : 0.0
            for line in lines { T(line.0, line.1, c, 0.6 + d, line.2 - d * 1.2, k, font: line.3, fit: 1.0) }
        }
        // 枠の線と角の点
        L(ink, [(0.05, 0.05), (1.15, 0.05), (1.15, 0.35), (0.05, 0.35), (0.05, 0.05)], 0.008, k)
        L(ink, [(0.07, 0.07), (1.13, 0.07), (1.13, 0.33), (0.07, 0.33), (0.07, 0.07)], 0.003, k)
    }) { u, v, c in
        let X = u * 1.2, Y = (1 - v) * 0.4
        // 横の板 2 枚
        let plank = Y < 0.2 ? 0 : 1
        var w = woodTone(X, Y, u, v, wood, seed + plank, along: true)
        w = w * (0.94 + 0.06 * hash(plank, 0, seed))
        if abs(Y - 0.2) < 0.0018 { w = Color(20, 14, 10) }
        if abs(Y - 0.2) < 0.006 && Y < 0.2 { w = w * 0.7 }
        // 彫りの影・絵の具
        let shadow = clamp01(c.b / 255)
        w = w * (1 - 0.55 * shadow)
        // 絵の具：かすれと欠け
        let chip = smooth(0.62, 0.8, cloud(u, v, 30, seed + 7, 3))
        let wear = 1 - 0.7 * chip * (0.5 + 0.5 * speck(u, v, 1536, seed + 8))
        let p = clamp01(c.r / 255) * wear
        let pc = paint * (0.9 + 0.14 * cloud(u, v, 40, seed + 9, 2))
        w = w.mix(pc, p)
        // 釘
        for (nx, ny) in [(0.025, 0.025), (1.175, 0.025), (0.025, 0.375), (1.175, 0.375)] where ((X - nx) * (X - nx) + (Y - ny) * (Y - ny)).squareRoot() < 0.006 { w = Color(52, 50, 48) }
        return grime(w, u, v, seed + 11, 0.1)
    }
}
shopBoard("xm_board_bratwurst", wood: Color(84, 56, 40), paint: Color(232, 218, 182), seed: 2201, lines: [("Bratwurst", 0.2, 0.2, "Baskerville-Bold")])
shopBoard("xm_board_mandeln", wood: Color(40, 70, 54), paint: Color(216, 172, 82), seed: 2301, lines: [("Gebrannte", 0.1, 0.27, "Copperplate-Bold"), ("Mandeln", 0.16, 0.14, "Copperplate-Bold")])
shopBoard("xm_board_crepes", wood: Color(120, 40, 38), paint: Color(238, 224, 192), seed: 2401, lines: [("Crêpes", 0.22, 0.2, "Cochin-Bold")])
shopBoard("xm_board_lebkuchen", wood: Color(62, 42, 32), paint: Color(224, 178, 88), seed: 2501, lines: [("Lebkuchen", 0.19, 0.2, "Palatino-Bold")])

// 停留所の標識。0.5 × 0.5 m。#108：黄色い円盤・緑の縁・緑の H（直径 35 または 45 cm）。円盤の外は取り付け板の灰色
sheet("xm_stop_h", 0.5, 0.5, 256, back: Color(70, 74, 78), bump: 0.2, draw: { k in
    D(Color(236, 236, 230), 0.25, 0.25, 0.234, 0.234, k)
    D(Color(0, 122, 76), 0.25, 0.25, 0.23, 0.23, k)
    D(Color(244, 188, 22), 0.25, 0.25, 0.196, 0.196, k)
    T("H", 0.34, Color(0, 112, 70), 0.25, 0.25, k, font: "DINAlternate-Bold")
}) { u, v, c in
    var o = c * (0.92 + 0.1 * cloud(u, v, 5, 2601, 3))
    // 縁のすり傷と、下にたまる汚れ
    if cloud(u, v, 22, 2602, 3) > 0.76 { o = o.mix(Color(150, 150, 146), 0.35) }
    return grime(o, u, v, 2603, 0.12) * (0.96 + 0.06 * speck(u, v, 256, 2604))
}

// 爆弾を置く所の印。0.8 × 0.8 m。市場の木の案内板：縦板 4 枚に、絵の具で 1 文字。#56 #60
// R = 文字の絵の具、G = 文字の縁取り（クリーム）、B = 彫りの影
func siteSign(_ letter: String, paint: Color, seed: Int) {
    sheet("xm_site_\(letter.lowercased())", 0.8, 0.8, 512, back: Color(0, 0, 0), bump: 0.5, draw: { k in
        let outline = Color(0, 255, 0), ink = Color(255, 0, 0), carve = Color(0, 0, 255)
        L(carve, [(0.07, 0.07), (0.73, 0.07), (0.73, 0.73), (0.07, 0.73), (0.07, 0.07)], 0.012, k)
        L(outline, [(0.09, 0.09), (0.71, 0.09), (0.71, 0.71), (0.09, 0.71), (0.09, 0.09)], 0.008, k)
        for (dx, dy) in [(-1.0, 0.0), (1, 0), (0, -1), (0, 1), (-0.7, -0.7), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7)] {
            T(letter, 0.62, outline, 0.4 + dx * 0.014, 0.37 + dy * 0.014, k, font: "Rockwell-Bold")
        }
        T(letter, 0.62, ink, 0.4, 0.37, k, font: "Rockwell-Bold")
    }) { u, v, c in
        let X = u * 0.8, Y = (1 - v) * 0.8
        let plank = Int(X / 0.2), fx = X / 0.2 - floor(X / 0.2)
        var w = woodTone(X, Y, u, v, Color(178, 136, 88).mix(Color(158, 118, 76), hash(plank, 0, seed)), seed + plank, along: false)
        if min(fx, 1 - fx) * 0.2 < 0.0022 { w = Color(30, 20, 14) }
        w = w * (0.88 + 0.12 * smooth(0, 0.1, min(fx, 1 - fx)))
        // 横の桟（裏の板）の釘
        for ny in [0.14, 0.66] { for nx in [0.1, 0.3, 0.5, 0.7] where ((X - nx) * (X - nx) + (Y - ny) * (Y - ny)).squareRoot() < 0.006 { w = Color(48, 46, 44) } }
        let shadow = clamp01(c.b / 255)
        w = w * (1 - 0.5 * shadow)
        let chip = smooth(0.64, 0.8, cloud(u, v, 24, seed + 7, 3))
        let wear = 1 - 0.6 * chip * (0.5 + 0.5 * speck(u, v, 512, seed + 8))
        // 板全体をクリーム色に塗る（木目が少し透ける）。赤い砂岩の柱や板壁の上でも字が立つように
        let cream = Color(232, 222, 194) * (0.94 + 0.08 * cloud(u, v, 20, seed + 12, 3))
        if min(fx, 1 - fx) * 0.2 >= 0.0022 { w = w.mix(cream, 0.82 * wear + 0.1) }
        w = w.mix(Color(46, 32, 24), clamp01(c.g / 255) * wear)
        w = w.mix(paint * (0.92 + 0.14 * cloud(u, v, 30, seed + 9, 2)), clamp01(c.r / 255) * wear)
        return grime(w, u, v, seed + 11, 0.1)
    }
}
siteSign("A", paint: Color(176, 38, 34), seed: 2701)
siteSign("B", paint: Color(34, 102, 64), seed: 2801)

// ---- 材質の表を出す ----
for (name, body) in materials { print("  \"\(name)\": \(body)") }
