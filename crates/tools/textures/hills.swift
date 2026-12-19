// HILLS の模様（hl_*.png）を作る。手本は harbor.swift
//   swiftc -O crates/tools/textures/hills.swift -o build/fps/hills-textures && build/fps/hills-textures crates/tools/textures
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


// ---- ここから HILLS 用の道具 ----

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

// 空の映り込み
func skyColor(_ u: Double, _ v: Double, _ seed: Int, _ top: Color, _ bottom: Color, _ amount: Double = 0.5) -> Color {
    var c = top.mix(bottom, v)
    let cl = cloud(u, v * 0.6, 3, seed, 4)
    c = c.mix(Color(238, 242, 246), smooth(0.5, 0.78, cl) * amount)
    return c
}

// 板の木目。slats 枚の縦板。gap は板の間の幅（板 1 枚に対する割合）
func oak(_ u: Double, _ v: Double, _ slats: Int, _ seed: Int, gap: Double, size: Double) -> Color {
    let x = u * Double(slats)
    let i = Int(floor(x))
    let fx = x - floor(x)
    let id = hash(i % slats, 0, seed)
    var c = Color(204, 168, 118).mix(Color(176, 136, 90), id)
    let grain = noise2(u, v, slats * 5, 5, seed + 3)
    let ring = sin((fx * 6 + grain * 5 + id * 9) * 3.14159) * 0.5 + 0.5
    c = c * (0.9 + grain * 0.12 + ring * 0.06)
    if hash(Int(u * size), Int(v * size * 0.15), seed + 7) > 0.9 { c = c * 0.86 }
    let round = pow(abs(fx - 0.5) * 2, 3)
    c = c * (1 - 0.16 * round)
    let g = gap / 2
    if fx < g || fx > 1 - g {
        return Color(46, 36, 28) * (0.8 + 0.4 * noise2(u, v, 6, 6, seed))
    }
    return c
}

// 石張り。3.6 m の周期で、900 × 1800 の板
func stoneTex(_ u: Double, _ v: Double, _ size: Double = 512) -> Color {
    let c = cell(u, v, 4, 2)
    let id = hash(c.ix, c.iy, 21)
    var col = Color(200, 196, 186).mix(Color(178, 178, 174), id)
    col = col * (0.93 + cloud(u, v, 6, 23, 3) * 0.14)
    let h = hash(Int(u * size), Int(v * size), 25)
    if h > 0.9 { col = col * 0.8 } else if h < 0.05 { col = col * 1.07 }
    if cloud(u, v, 40, 27, 2) > 0.62 { col = col * 0.95 }
    let d = edgeDist(c, 0.9, 1.8)
    if d < 0.012 && d > 0.005 { col = col * 1.04 }
    return col.mix(Color(92, 90, 86), jmask(c, 0.9, 1.8, 0.01))
}

// 打放しコンクリート。cols × rows の型枠、P コンの穴
func concreteTex(_ u: Double, _ v: Double, _ base: Color, _ cols: Int, _ rows: Int, _ wm: Double, _ hm: Double, seed: Int, holes: Bool, size: Double) -> Color {
    let c = cell(u, v, cols, rows)
    let id = hash(c.ix, c.iy, seed)
    var col = base * (0.94 + id * 0.1)
    col = col * (0.88 + cloud(u, v, 5, seed + 3, 4) * 0.26)
    // 型枠の板の目（縦）
    col = col * (0.97 + noise2(u, v, 90, 3, seed + 5) * 0.06)
    // 気泡
    if hash(Int(u * size), Int(v * size), seed + 9) > 0.985 { col = col * 0.7 }
    // 雨だれ
    let streak = noise2(u, v, 40, 2, seed + 11)
    col = col * (1 - 0.13 * smooth(0.6, 0.9, streak) * (0.4 + v * 0.8))
    if holes {
        for (hx, hy) in [(0.25, 0.17), (0.75, 0.17), (0.25, 0.5), (0.75, 0.5), (0.25, 0.83), (0.75, 0.83)] {
            let dx = (c.fx - hx) * wm, dy = (c.fy - hy) * hm
            let r = (dx * dx + dy * dy).squareRoot()
            if r < 0.011 { col = col * 0.42 } else if r < 0.019 { col = col * 0.78 }
        }
    }
    let line = jmask(c, wm, hm, 0.006)
    return col.mix(base * 0.55, line * 0.8)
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

let gothic6 = "HiraginoSans-W6"
let gothic8 = "HiraginoSans-W8"
let hnBold = "HelveticaNeue-Bold"
let hnMedium = "HelveticaNeue-Medium"

// 切り文字。面 r、側面 g、影 b に分けて描き、inlay で金属にする
func cut(_ string: String, _ size: Double, _ x: Double, _ y: Double, _ k: CGFloat, font: String, anchor: CGFloat = 0.5, kern: Double = 0, fit: Double = 0) {
    let d = min(0.02, size * 0.05)
    T(string, size, Color(0, 0, 255), x + d * 1.4, y - d * 1.8, k, font: font, anchor: anchor, kern: kern, fit: fit)
    T(string, size, Color(0, 255, 255), x + d * 0.6, y - d * 0.8, k, font: font, anchor: anchor, kern: kern, fit: fit)
    T(string, size, Color(255, 255, 255), x, y, k, font: font, anchor: anchor, kern: kern, fit: fit)
}
func inlay(_ base: Color, _ m: Color, _ u: Double, _ v: Double, _ size: Double, _ seed: Int, metal metalColor: Color = Color(206, 208, 208)) -> Color {
    let face = m.r / 255, edge = max(0, m.g / 255 - face), shadow = max(0, m.b / 255 - m.g / 255)
    var c = base * (1 - 0.5 * shadow)
    c = c.mix(Color(120, 122, 124), edge)
    let metal = brushed(metalColor, u, v, size, seed, horizontal: true, amount: 0.04) * (0.95 + 0.1 * (1 - v))
    return c.mix(metal, face)
}

// ================= 繰り返す模様 =================

// 御影石の床。600 × 1200 の板、半分ずらして貼る。1 枚は 2.4 m
tile("hl_granite", 512, 2.4, bump: 0.5) { u, v, _ in
    let c = cell(u, v, 4, 2, rowShift: 0.5)
    let id = hash(c.ix, c.iy, 3)
    var base = Color(142, 144, 148).mix(Color(120, 122, 128), id)
    base = base * (0.92 + cloud(u, v, 4, 5, 3) * 0.16)
    let h = hash(Int(u * 512), Int(v * 512), 7)
    if h > 0.97 { base = base * 0.62 } else if h < 0.03 { base = base * 1.12 }
    if noise(u, v, 150, 11) > 0.76 { base = base * 0.86 }
    if noise(u, v, 90, 13) < 0.2 { base = base * 1.05 }
    // 磨いた面のうっすらした映り込み
    base = base * (1 + 0.05 * sin((u + v * 0.5) * 6.2832 * 2 + id * 6))
    return base.mix(Color(52, 52, 54), jmask(c, 0.6, 1.2, 0.005))
}

// 広場の舗装。300 × 600 の平板。1 枚は 2.4 m
tile("hl_paving", 512, 2.4, bump: 0.9) { u, v, _ in
    let c = cell(u, v, 8, 4, rowShift: 0.5)
    let id = hash(c.ix, c.iy, 31)
    var base = Color(152, 147, 138).mix(Color(132, 130, 126), id)
    if id > 0.95 { base = Color(108, 106, 104) }   // ところどころ濃い石
    base = base * (0.9 + cloud(u, v, 6, 33, 4) * 0.2)
    let h = hash(Int(u * 512), Int(v * 512), 35)
    base = base * (0.94 + h * 0.1)
    if cloud(u, v, 24, 37, 2) > 0.78 { base = base * 0.96 }
    let d = edgeDist(c, 0.3, 0.6)
    if d < 0.02 { base = base * (0.94 + d * 3) }
    let j = jmask(c, 0.3, 0.6, 0.012)
    return base.mix(Color(112, 108, 100) * (0.8 + hash(Int(u * 512), Int(v * 512), 39) * 0.3), j)
}

// 歩道のインターロッキング。200 × 100 を半分ずらす。1 枚は 1.2 m
tile("hl_sidewalk", 256, 1.2, bump: 1.0) { u, v, _ in
    let c = cell(u, v, 6, 12, rowShift: 0.5)
    let id = hash(c.ix, c.iy, 41)
    var base = id < 0.28 ? Color(150, 110, 96) : Color(150, 150, 148)
    base = base.mix(Color(126, 126, 124), hash(c.ix, c.iy, 43) * 0.5)
    base = base * (0.88 + cloud(u, v, 8, 45, 3) * 0.25)
    base = base * (0.9 + hash(Int(u * 256), Int(v * 256), 47) * 0.16)
    let j = jmask(c, 0.2, 0.1, 0.008)
    return base.mix(Color(96, 90, 80), j * 0.9)
}

// アスファルト。1 枚は 4 m
tile("hl_asphalt", 256, 4, bump: 1.2) { u, v, _ in
    var c = gray(66) * (0.86 + cloud(u, v, 5, 51, 4) * 0.3)
    let h = hash(Int(u * 256), Int(v * 256), 53)
    if h > 0.9 { c = c * 1.5 } else if h < 0.12 { c = c * 0.7 }
    if cloud(u, v, 32, 55, 2) > 0.7 { c = c * 1.12 }
    return Color(c.r, c.g, c.b * 1.03)
}

// 荷さばき場の床。白っぽいコンクリートに塗床の擦れとタイヤ跡。1 枚は 4 m
tile("hl_concrete_floor", 256, 4, bump: 0.4) { u, v, _ in
    var c = Color(200, 200, 194) * (0.9 + cloud(u, v, 4, 61, 4) * 0.2)
    c = c * (0.97 + hash(Int(u * 256), Int(v * 256), 63) * 0.05)
    // 塗床の擦れ
    let scuff = noise2(u, v, 6, 16, 65)
    c = c.mix(Color(172, 176, 174), smooth(0.6, 0.9, scuff) * 0.3)
    // タイヤ跡。ゆるく曲がる黒い帯
    for (i, y0) in [0.3, 0.38, 0.72, 0.8].enumerated() {
        let y = y0 + 0.012 * sin(u * 6.2832 + Double(i)) + 0.01 * (noise2(u, v, 3, 3, 69) - 0.5)
        let band = smooth(0.02, 0.006, abs(v - y))
        let broken = smooth(0.4, 0.7, cloud(u, v * 0.2, 10, 67 + i, 3))
        c = c.mix(Color(96, 94, 92), band * broken * 0.4)
    }
    return c
}

// 事務室のタイルカーペット 500 角。筋の向きが市松。1 枚は 2 m
tile("hl_carpet", 256, 2, bump: 0.6) { u, v, _ in
    let c = cell(u, v, 4, 4)
    let even = (c.ix + c.iy) % 2 == 0
    let across = even ? c.fy : c.fx
    let stripe = sin(across * 6.2832 * 8) * 0.5 + 0.5
    let lot = 0.96 + hash(c.ix, c.iy, 71) * 0.08
    var col = Color(116, 118, 122) * (0.9 + stripe * 0.1) * lot
    col = col * (0.92 + hash(Int(u * 256), Int(v * 256), 73) * 0.12)
    col = col * (0.94 + cloud(u, v, 6, 75, 3) * 0.12)
    let d = edgeDist(c, 0.5, 0.5)
    return col.mix(Color(70, 72, 76), smooth(0.004, 0.0, d) * 0.7)
}

// 植え込みの土。1 枚は 1 m
tile("hl_soil", 256, 1, bump: 1.4) { u, v, _ in
    var c = Color(62, 44, 32) * (0.78 + cloud(u, v, 6, 81, 4) * 0.5)
    c = c * (0.85 + hash(Int(u * 256), Int(v * 256), 83) * 0.3)
    let p = voronoi(u, v, 13, 85)
    if p.id > 0.55 && p.d < 0.12 + 0.3 * (p.id - 0.55) {
        let shade = 1.15 - p.d * 2 - p.dy * 0.2
        c = Color(124, 112, 98).mix(Color(90, 82, 74), p.id) * shade
    }
    return c
}

// 壁と外装の石張り
tile("hl_stone", 512, 3.6, bump: 0.8) { u, v, _ in stoneTex(u, v) }

// 事務室と EV ホールの壁。白いクロス。1 枚は 4 m
tile("hl_plaster", 256, 4, bump: 0.3) { u, v, _ in
    var c = Color(232, 230, 222) * (0.95 + cloud(u, v, 5, 91, 3) * 0.08)
    c = c * (0.985 + noise2(u, v, 128, 4, 93) * 0.03)
    // クロスの継ぎ目（幅 0.92 m）
    let seam = abs(frac(u * 4 * 1.0) - 0.0)
    if min(seam, 1 - seam) < 0.004 { c = c * 0.93 }
    // 下の汚れ
    c = c * (1 - 0.1 * smooth(0.82, 1.0, v) * (0.5 + cloud(u, v, 12, 95, 2)))
    return c
}

// 打放しコンクリート。900 × 1800 の型枠、P コン
tile("hl_concrete", 512, 3.6, bump: 1.0) { u, v, _ in
    concreteTex(u, v, Color(158, 156, 150), 4, 2, 0.9, 1.8, seed: 101, holes: true, size: 512)
}

// 木の縦ルーバー。1 枚は 2 m
tile("hl_wood", 512, 2, bump: 1.2) { u, v, _ in oak(u, v, 24, 111, gap: 0.24, size: 512) }

// アルミのパネル。1 m 角
tile("hl_alu", 256, 2, bump: 0.5) { u, v, _ in
    let c = cell(u, v, 2, 2)
    var col = brushed(Color(190, 194, 196), u, v, 256, 121, horizontal: true, amount: 0.04)
    col = col * (0.95 + hash(c.ix, c.iy, 123) * 0.06) * (0.96 + cloud(u, v, 3, 125, 3) * 0.08)
    return col.mix(Color(100, 104, 106), jmask(c, 1, 1, 0.006) * 0.9)
}

// ステンレスのヘアライン
tile("hl_stainless", 256, 1, bump: 0.2) { u, v, _ in
    var c = brushed(Color(182, 184, 186), u, v, 256, 131, horizontal: true, amount: 0.07)
    c = c * (0.94 + cloud(u, v, 2, 133, 3) * 0.14)
    return c
}

// カーテンウォール。方立 1.4 m おき、階高 4.2 m。1 枚は 4.2 m
tile("hl_curtain", 512, 4.2, bump: 0.3) { u, v, _ in
    let um = frac(u * 3)
    let dm = min(um, 1 - um) * 1.4
    let alu = Color(176, 180, 182)
    // 横の枠: 床の線（v = 0 のまたぎ）とスパンドレルの上端
    let dTop = min(v, 1 - v) * 4.2
    let dSpan = abs(v - 0.785) * 4.2
    if dTop < 0.03 || dSpan < 0.03 {
        return alu * (dTop < 0.03 ? 0.9 : 1.0) * (0.95 + hash(Int(u * 512), 0, 141) * 0.06)
    }
    if dm < 0.03 {
        return alu * (0.98 - dm * 2)
    }
    if dm < 0.045 { return Color(60, 70, 78) }
    if v > 0.785 {
        // スパンドレル。不透明な暗い青灰色
        var s = Color(66, 82, 92) * (0.9 + cloud(u, v, 4, 143, 3) * 0.25)
        s = s.mix(skyColor(u, 0.4, 145, Color(100, 130, 150), Color(120, 140, 154)), 0.2)
        return s
    }
    let pane = hash(Int(floor(u * 3)) % 3, 0, 147)
    var g = skyColor(u * 1.0, v * 1.0, 149, Color(86, 124, 156), Color(138, 164, 182))
    g = g * (0.92 + pane * 0.14)
    // 斜めの映り込み帯
    g = g * (1 + 0.1 * pow(max(0, sin((u * 3 * 2 + v * 1.5) * 3.14159 * 2)), 6))
    return g
}

// 内側から見た窓。方立 1.8 m おき（1 枚に 2 本）、ブラインド。1 枚は 3.6 m
tile("hl_window", 512, 3.6, bump: 0.3) { u, v, _ in
    let um = frac(u * 2)
    let dm = min(um, 1 - um) * 1.8
    let dv = min(v, 1 - v) * 3.6
    if dm < 0.04 || dv < 0.04 {
        let frame = Color(218, 220, 220)
        let inner = (dm < 0.04 ? dm : dv)
        return frame * (0.9 + inner * 2.5) * (0.97 + cloud(u, v, 4, 151, 2) * 0.06)
    }
    // ブラインド（上 27%）
    if v < 0.27 {
        let y = (v - 0.012) / 0.258
        let slat = frac(y * 17)
        var b = Color(226, 222, 212) * (0.88 + cloud(u, v, 5, 153, 2) * 0.1)
        b = b * (slat < 0.14 ? 0.62 : (slat < 0.3 ? 1.0 : 0.96 + (1 - slat) * 0.06))
        if v > 0.255 { b = b * 0.8 }
        return b
    }
    // 外。空と、向かいのビルのぼやけた形
    var sky = Color(196, 220, 240).mix(Color(236, 240, 242), smooth(0.27, 0.8, v))
    sky = sky.mix(Color(250, 250, 250), smooth(0.5, 0.78, cloud(u, v * 0.7, 3, 155, 3)) * 0.3)
    let n = 16.0
    let x = u * n
    let i = Int(floor(x)) % 16
    let f = x - floor(x)
    let h0 = 0.18 + 0.36 * hash(i, 0, 157)
    let h1 = 0.18 + 0.36 * hash((i + 1) % 16, 0, 157)
    let hh = lerp(h0, h1, smooth(0.8, 1.0, f))
    let top = 0.95 - hh
    let bld = smooth(top, top + 0.012, v)
    let tone = 150 + 28 * hash(i, 1, 159)
    var b = Color(tone, tone + 12, tone + 24)
    // ぼやけた窓の列
    b = b * (0.94 + 0.08 * sin(v * 3.6 / 4.2 * 6.2832 * 6))
    var c = sky.mix(b, bld * 0.85)
    // 地上のもや
    c = c.mix(Color(214, 218, 220), smooth(0.86, 1.0, v) * 0.6)
    return c
}

// となりのビル（灰色の石に縦長の窓）。1 枚は 8 m
tile("hl_neighbor_a", 512, 8, bump: 0.5) { u, v, _ in
    let s = cell(u, v, 5, 4)
    var wall = Color(146, 146, 144) * (0.88 + cloud(u, v, 6, 161, 4) * 0.2) * (0.95 + hash(s.ix, s.iy, 163) * 0.08)
    wall = wall.mix(Color(96, 96, 94), jmask(s, 1.6, 2.0, 0.012) * 0.8)
    wall = wall * (1 - 0.12 * smooth(0.55, 0.9, noise2(u, v, 40, 3, 165)))
    let c = cell(u, v, 5, 2)
    let wx = c.fx, wy = c.fy
    if wx > 0.219 && wx < 0.781 && wy > 0.2 && wy < 0.85 {
        let inX = min(wx - 0.219, 0.781 - wx) * 1.6
        let inY = min(wy - 0.2, 0.85 - wy) * 4
        if inX < 0.04 || inY < 0.04 { return Color(70, 72, 74) }
        if abs(wx - 0.5) * 1.6 < 0.02 { return Color(110, 114, 116) }
        let g = skyColor(u * 5, (wy - 0.2) / 0.65, 167, Color(66, 88, 108), Color(40, 54, 68), 0.12)
        return g * (0.85 + hash(c.ix, c.iy, 169) * 0.3)
    }
    if wx > 0.19 && wx < 0.81 && wy > 0.85 && wy < 0.88 { return Color(176, 174, 168) }
    // 窓の下の汚れ
    if wx > 0.22 && wx < 0.78 && wy > 0.88 { wall = wall * 0.9 }
    return wall
}

// となりのビル（茶色のタイルに横長の窓）。1 枚は 8 m
tile("hl_neighbor_b", 512, 8, bump: 0.6) { u, v, _ in
    let t = cell(u, v, 20, 40)
    var wall = Color(118, 72, 52).mix(Color(96, 58, 42), hash(t.ix, t.iy, 171)) * (0.88 + cloud(u, v, 5, 173, 3) * 0.2)
    wall = wall.mix(Color(70, 56, 48), jmask(t, 0.4, 0.2, 0.012) * 0.7)
    let f = cell(u, v, 1, 2)
    let wy = f.fy
    if wy > 0.24 && wy < 0.76 {
        if wy < 0.28 || wy > 0.72 { return Color(66, 56, 50) }
        let um = frac(u * 4)
        let dm = min(um, 1 - um) * 2.0
        if dm < 0.04 { return Color(78, 66, 58) }
        let g = skyColor(u * 4, (wy - 0.28) / 0.44, 175, Color(70, 94, 114), Color(42, 56, 70), 0.12)
        return g * (0.85 + hash(Int(floor(u * 4)), f.iy, 177) * 0.3)
    }
    if wy >= 0.76 && wy < 0.8 { return Color(176, 160, 142) }
    return wall
}

// 向かいのビル（白いパネルに横連窓）。1 枚は 8 m
tile("hl_neighbor_c", 512, 8, bump: 0.4) { u, v, _ in
    let p = cell(u, v, 4, 8)
    var wall = Color(228, 230, 230) * (0.94 + cloud(u, v, 5, 181, 3) * 0.08) * (0.97 + hash(p.ix, p.iy, 183) * 0.04)
    wall = wall.mix(Color(150, 152, 154), jmask(p, 2, 1, 0.014) * 0.8)
    let f = cell(u, v, 1, 2)
    let wy = f.fy
    if wy > 0.3 && wy < 0.7 {
        if wy < 0.32 || wy > 0.68 { return Color(212, 214, 214) }
        let um = frac(u * 8)
        let dm = min(um, 1 - um)
        if dm < 0.03 { return Color(204, 206, 206) }
        let g = skyColor(u * 4, (wy - 0.32) / 0.36, 185, Color(76, 110, 142), Color(46, 68, 90), 0.12)
        return g * (0.88 + hash(Int(floor(u * 8)), f.iy, 187) * 0.24)
    }
    return wall * (1 - 0.08 * smooth(0.7, 0.9, wy))
}

// ビルの 1 階の店のガラス面。方立 1.5 m おき。1 枚は 6 m
tile("hl_neighbor_base", 512, 6, bump: 0.4) { u, v, _ in
    let um = frac(u * 4)
    let dm = min(um, 1 - um) * 1.5
    if v < 0.07 { return Color(58, 60, 64) * (0.92 + cloud(u, v, 6, 191, 2) * 0.16) }
    if v > 0.9 { return Color(84, 84, 86) * (0.85 + hash(Int(u * 512), Int(v * 512), 193) * 0.2) }
    if dm < 0.04 { return Color(74, 78, 82) * (0.9 + 0.2 * dm * 10) }
    let pane = Int(floor(u * 4)) % 4
    let y = (v - 0.07) / 0.83
    var c = Color(224, 184, 128).mix(Color(150, 108, 74), y)
    // 棚と並んだ物
    let rows = cell(u, v, 16, 6)
    let item = hash(rows.ix, rows.iy, 195 + pane)
    if rows.fy > 0.3 && rows.fy < 0.9 && item > 0.55 {
        let tint = [Color(170, 60, 50), Color(70, 110, 150), Color(220, 200, 150), Color(90, 120, 80)][Int(item * 40) % 4]
        c = c.mix(tint * 0.9, 0.2)
    }
    c = c * (0.9 + cloud(u, v, 5, 197, 3) * 0.2)
    // 天井の明かり
    let lx = frac(u * 4 * 2) - 0.5
    let light = max(0, 1 - ((lx * lx) * 20 + pow((v - 0.1) * 6, 2)))
    c = c.mix(Color(255, 240, 200), light * 0.8)
    // 通りの映り込み（上ほど強い）
    c = c.mix(Color(150, 174, 196), (1 - y) * 0.35)
    c = c * (1 + 0.08 * pow(max(0, sin((u * 4 * 2 + v) * 3.14159 * 2)), 8))
    return c
}

// 事務室のシステム天井。640 角、T バー。1 枚は 3.2 m
tile("hl_ceiling", 256, 3.2, bump: 0.5) { u, v, _ in
    let c = cell(u, v, 5, 5)
    var col = Color(238, 238, 234) * (0.95 + hash(c.ix, c.iy, 201) * 0.04)
    let pin = hash(Int(u * 256 / 2), Int(v * 256 / 2), 203)
    if pin > 0.9 { col = col * 0.93 }
    col = col * (0.96 + cloud(u, v, 5, 205, 2) * 0.06)
    let d = edgeDist(c, 0.64, 0.64)
    if d < 0.012 { return Color(206, 208, 208) * (0.9 + d * 8) }
    if d < 0.02 { col = col * 0.92 }
    return col
}

// ロビーの天井。アルミのスパンドレル、100 mm の板。1 枚は 2.4 m
tile("hl_ceiling_lobby", 256, 2.4, bump: 0.8) { u, v, _ in
    let f = frac(u * 24)
    var c = Color(224, 226, 226) * (0.94 + hash(Int(u * 24), 0, 211) * 0.05)
    c = c * (0.94 + cloud(u, v, 3, 213, 3) * 0.1)
    if f < 0.1 { return Color(90, 92, 94) * (0.85 + f * 2) }
    if f < 0.2 { c = c * (0.86 + (f - 0.1) * 1.4) }
    else if f > 0.9 { c = c * (1 - (f - 0.9) * 2.2) }
    // 継ぎ目
    let s = frac(v * 2)
    if min(s, 1 - s) < 0.006 { c = c * 0.8 }
    return c
}

// 荷さばき場の天井と梁。少し暗い打放し。1 枚は 4 m
tile("hl_slab", 256, 4, bump: 1.0) { u, v, _ in
    concreteTex(u, v, Color(118, 116, 112), 4, 2, 1.0, 2.0, seed: 221, holes: false, size: 256)
}

// エスカレーターのステップ。細い溝のあるアルミ、前に黄色の線。1 枚は 1 m
tile("hl_esc_step", 256, 1, bump: 1.0) { u, v, _ in
    if v > 0.9 {
        var y = Color(232, 190, 34) * (0.9 + cloud(u, v, 6, 231, 2) * 0.15)
        if v > 0.9 && v < 0.915 { y = y * 0.8 }
        return y
    }
    let f = frac(u * 60)
    var c = Color(150, 154, 156) * (0.92 + cloud(u, v, 4, 233, 3) * 0.14)
    if f < 0.35 { c = c * 0.45 } else if f < 0.5 { c = c * 1.1 }
    c = c * (1 - 0.15 * smooth(0.75, 0.9, v))
    return c
}

// ガラスの手すり。青緑がかったガラス、縁に少し緑。1 枚は 2 m
tile("hl_glass", 256, 2, bump: 0.1) { u, v, _ in
    var c = Color(176, 214, 208).mix(Color(150, 196, 196), v)
    c = c.mix(Color(232, 244, 244), smooth(0.55, 0.8, cloud(u, v, 2, 241, 3)) * 0.35)
    c = c * (1 + 0.1 * pow(max(0, sin((u + v) * 6.2832)), 6))
    let d = min(min(u, 1 - u), min(v, 1 - v))
    let g = smooth(0.05, 0.0, d)
    return c.mix(Color(70, 140, 116), g * 0.8)
}

// 黒いゴム・樹脂
tile("hl_rubber", 128, 1, bump: 0.5) { u, v, _ in
    gray(24) * (0.85 + hash(Int(u * 128), Int(v * 128), 251) * 0.3) * (0.9 + cloud(u, v, 4, 253, 3) * 0.2)
}

// 机の天板。白いメラミン
tile("hl_desk", 256, 2, bump: 0.2) { u, v, _ in
    var c = Color(238, 238, 234) * (0.97 + cloud(u, v, 4, 261, 3) * 0.05)
    c = c * (0.98 + hash(Int(u * 256), Int(v * 256), 263) * 0.03)
    // うっすらした使用跡
    c = c * (1 - 0.06 * smooth(0.65, 0.9, cloud(u, v, 9, 265, 3)))
    return c
}

// 机の脚・袖机。明るい灰の鋼板
tile("hl_desk_side", 256, 1, bump: 0.3) { u, v, _ in
    var c = Color(190, 192, 192) * (0.96 + cloud(u, v, 4, 271, 3) * 0.08)
    c = c * (0.97 + hash(Int(u * 256), Int(v * 256), 273) * 0.05)
    return c
}

// 机の衝立。灰色の布張り
tile("hl_partition", 256, 1, bump: 0.7) { u, v, _ in
    let weave = (Int(u * 128) + Int(v * 128)) % 2 == 0 ? 1.0 : 0.9
    let t = hash(Int(u * 128), Int(v * 128), 281)
    return Color(138, 140, 144) * weave * (0.9 + t * 0.14) * (0.94 + cloud(u, v, 4, 283, 3) * 0.1)
}

// 椅子・ソファの布。濃い灰〜紺の織り
tile("hl_fabric", 256, 1, bump: 0.7) { u, v, _ in
    let a = Int(u * 128), b = Int(v * 128)
    let weave = ((a / 1 + b / 1) % 4 < 2) ? 1.0 : 0.82
    let t = hash(a, b, 291)
    return Color(54, 58, 72) * weave * (0.88 + t * 0.2) * (0.9 + cloud(u, v, 4, 293, 3) * 0.2)
}

// 植木と生垣の葉。1 枚は 2 m
tile("hl_leaf", 256, 2, bump: 0.8) { u, v, _ in
    let p = voronoi(u, v, 22, 301)
    var c = Color(34, 76, 36).mix(Color(64, 108, 46), p.id)
    c = c.mix(Color(26, 64, 34), cloud(u, v, 5, 303, 3) * 0.5)
    // 葉の縁と中脈
    let shade = 1.15 - p.d * 0.9 - p.dx * 0.12
    c = c * shade
    if abs(p.dx * 0.7 + p.dy * 0.7) < 0.04 && p.d < 0.6 { c = c * 1.18 }
    if p.d > 0.62 { c = c * 0.55 }
    return c
}

// 木の幹
tile("hl_bark", 256, 1, bump: 1.5) { u, v, _ in
    let warp = (noise2(u, v, 4, 2, 315) - 0.5) * 0.04
    let ridge = abs(noise2(u + warp, v, 36, 2, 311) * 2 - 1)
    var c = Color(98, 84, 70) * (0.75 + ridge * 0.45)
    c = c * (0.85 + noise2(u, v, 90, 6, 313) * 0.3)
    if ridge < 0.1 { c = c * (0.55 + ridge * 4) }
    return c
}

// 黄と黒のしま。1 枚は 0.8 m
tile("hl_hazard", 256, 0.8, bump: 0.2) { u, v, _ in
    let stripe = ((u + v) * 4).truncatingRemainder(dividingBy: 1) < 0.5
    return worn(stripe ? Color(232, 186, 30) : Color(34, 34, 36), u, v, 321, rust: 0.2)
}

// 床の黄色い線。少しかすれる。1 枚は 1 m
tile("hl_paint_yellow", 256, 1, bump: 0.3) { u, v, _ in
    var c = Color(230, 184, 32) * (0.92 + cloud(u, v, 5, 331, 3) * 0.15)
    let wear = cloud(u, v, 14, 333, 3)
    if wear > 0.6 { c = c.mix(Color(186, 184, 176), smooth(0.6, 0.8, wear) * 0.7) }
    c = c * (0.94 + hash(Int(u * 256), Int(v * 256), 335) * 0.1)
    return c
}

// 樹脂パレット（青、格子）。1 枚は 1.2 m
tile("hl_pallet", 256, 1.2, bump: 1.2) { u, v, _ in
    let c = cell(u, v, 6, 6)
    let inner = c.fx > 0.22 && c.fx < 0.78 && c.fy > 0.22 && c.fy < 0.78
    var col = Color(30, 84, 176) * (0.9 + cloud(u, v, 6, 341, 3) * 0.2)
    col = col * (0.94 + hash(Int(u * 256), Int(v * 256), 343) * 0.1)
    if inner {
        let d = min(min(c.fx - 0.22, 0.78 - c.fx), min(c.fy - 0.22, 0.78 - c.fy))
        return Color(10, 20, 36) * (0.8 + d * 1.5)
    }
    let e = edgeDist(c, 0.2, 0.2)
    if e < 0.012 { col = col * 0.7 }
    return col
}

// 段ボールの荷をストレッチフィルムで巻いたもの。1 枚は 1.2 m
tile("hl_carton", 256, 1.2, bump: 0.8) { u, v, _ in
    let b = cell(u, v, 3, 4)
    var c = Color(178, 140, 94).mix(Color(158, 120, 80), hash(b.ix, b.iy, 351)) * (0.94 + cloud(u, v, 6, 353, 3) * 0.1)
    // 箱の上下のテープ
    if abs(b.fy - 0.5) < 0.04 && b.fx > 0.02 { c = Color(190, 160, 110) }
    // 送り状の札
    if hash(b.ix, b.iy, 355) > 0.45 && b.fx > 0.15 && b.fx < 0.5 && b.fy > 0.6 && b.fy < 0.9 {
        c = Color(236, 236, 230)
        let bar = frac((b.fx - 0.15) * 40)
        if b.fy < 0.78 && b.fy > 0.65 && bar < 0.5 && hash(Int((b.fx - 0.15) * 80), b.iy, 357) > 0.3 { c = gray(40) }
    }
    c = c.mix(Color(60, 44, 30), jmask(b, 0.4, 0.3, 0.008) * 0.8)
    // ストレッチフィルム。細い横筋と白いてかり
    let wrap = noise2(u, v, 3, 90, 359)
    c = c.mix(Color(236, 238, 240), 0.06 + smooth(0.62, 0.9, wrap) * 0.14)
    c = c * (1 + 0.06 * pow(max(0, sin((u * 2 + v * 0.0 + noise2(u, v, 4, 4, 361) * 0.3) * 6.2832)), 8))
    return c
}

// カゴ台車の金網。1 枚は 1 m
tile("hl_cage", 256, 1, bump: 1.0) { u, v, _ in
    let fx = frac(u * 10), fy = frac(v * 10)
    let wx = min(fx, 1 - fx) * 0.1, wy = min(fy, 1 - fy) * 0.1
    let wire = min(wx, wy)
    if wire < 0.0045 {
        let hi = wx < wy ? 1.0 - wx * 100 : 1.0 - wy * 100
        return Color(188, 192, 194) * (0.85 + hi * 0.2) * (0.9 + cloud(u, v, 5, 371, 2) * 0.2)
    }
    return gray(26) * (0.8 + cloud(u, v, 4, 373, 2) * 0.4)
}

// タイヤ。黒、溝
tile("hl_tire", 256, 1, bump: 1.5) { u, v, _ in
    var c = gray(30) * (0.9 + hash(Int(u * 256), Int(v * 256), 381) * 0.2)
    // 縦の溝 3 本
    for g in [0.2, 0.5, 0.8] where abs(v - g) < 0.03 { c = c * 0.4 }
    // 横の溝（斜め）
    let f = frac(u * 12 + (v - 0.2) * 1.5)
    if f < 0.12 && v > 0.1 && v < 0.9 { c = c * 0.5 }
    return c * (0.85 + cloud(u, v, 5, 383, 3) * 0.3)
}

// 箱車の荷台のアルミの外板（縦の筋）。1 枚は 2 m
tile("hl_truck_box", 256, 2, bump: 1.0) { u, v, _ in
    let f = frac(u * 20)
    var c = Color(206, 210, 212) * (0.92 + cloud(u, v, 3, 391, 3) * 0.14)
    if f < 0.14 { c = c * 0.62 } else if f < 0.3 { c = c * 1.05 } else if f > 0.9 { c = c * 0.85 }
    // 板の継ぎ目とリベット
    let s = frac(v * 2)
    if min(s, 1 - s) < 0.008 { c = c * 0.7 }
    if min(s, 1 - s) < 0.03 && f > 0.4 && f < 0.6 { c = c * 0.8 }
    return c * (1 - 0.12 * smooth(0.82, 1.0, v) * (0.6 + noise2(u, v, 20, 3, 393) * 0.6))
}

// トラックの運転台の白い塗装。1 枚は 2 m
tile("hl_truck_cab", 256, 2, bump: 0.2) { u, v, _ in
    var c = Color(232, 232, 228) * (0.95 + cloud(u, v, 4, 401, 3) * 0.08)
    c = c * (0.98 + hash(Int(u * 256), Int(v * 256), 403) * 0.03)
    return c * (1 - 0.1 * smooth(0.85, 1.0, v) * (0.5 + cloud(u, v, 10, 405, 2)))
}

// フラッパーゲートの本体（ステンレス）
tile("hl_gate", 256, 1, bump: 0.3) { u, v, _ in
    var c = brushed(Color(168, 170, 172), u, v, 256, 411, horizontal: false, amount: 0.05)
    c = c * (0.94 + cloud(u, v, 2, 413, 3) * 0.14)
    let s = frac(v * 2)
    if min(s, 1 - s) < 0.006 { c = c * 0.6 }
    return c
}

// ゲートの天面。黒いガラス、カード読み取り部の小さな光
tile("hl_gate_top", 256, 1, bump: 0.1) { u, v, _ in
    var c = gray(20) * (0.9 + cloud(u, v, 3, 421, 3) * 0.25)
    c = c * (1 + 0.5 * pow(max(0, sin((u * 1 + v) * 6.2832 + 0.7)), 10))
    let dx = u - 0.5, dy = v - 0.5
    if abs(dx) < 0.1 && abs(dy) < 0.075 {
        c = Color(30, 34, 40) * (0.9 + 0.2 * (0.5 - dy))
        if abs(dx) > 0.092 || abs(dy) > 0.067 { c = gray(10) }
    }
    // 読み取り部の淡い光
    let r = (dx * dx + dy * dy).squareRoot()
    if abs(r - 0.04) < 0.004 || abs(r - 0.025) < 0.004 || r < 0.01 { c = c.mix(Color(110, 210, 235), 0.55) }
    if abs(dx) < 0.03 && abs(dy + 0.055) < 0.005 { c = Color(70, 210, 120) }
    return c
}

// 自販機の側面・上面（白い塗装）
tile("hl_vend_body", 256, 1, bump: 0.2) { u, v, _ in
    var c = Color(234, 234, 230) * (0.96 + cloud(u, v, 3, 431, 3) * 0.06)
    c = c * (1 - 0.1 * smooth(0.8, 1.0, v))
    return c
}

// 複合機の側面（明るい灰の樹脂）
tile("hl_copier_body", 256, 1, bump: 0.5) { u, v, _ in
    var c = Color(196, 198, 196) * (0.95 + cloud(u, v, 3, 441, 3) * 0.08)
    c = c * (0.97 + hash(Int(u * 256), Int(v * 256), 443) * 0.05)
    if abs(v - 0.5) < 0.004 { c = c * 0.7 }
    return c
}

// 消火栓の箱の側面（赤い鋼板）
tile("hl_hydrant_box", 256, 1, bump: 0.3) { u, v, _ in
    var c = Color(172, 30, 28) * (0.92 + cloud(u, v, 4, 451, 3) * 0.14)
    c = c * (0.97 + hash(Int(u * 256), Int(v * 256), 453) * 0.04)
    if cloud(u, v, 20, 455, 2) > 0.8 { c = c.mix(Color(150, 70, 62), 0.4) }
    return c
}

// スチール書庫の扉。ライトグレー、扉 0.9 m おき、取っ手。1 枚は 0.9 m
tile("hl_cabinet", 256, 0.9, bump: 0.5) { u, v, _ in
    var c = Color(196, 198, 198) * (0.96 + cloud(u, v, 3, 461, 3) * 0.06)
    c = c * (0.98 + hash(Int(u * 256), Int(v * 256), 463) * 0.03)
    let d = min(min(u, 1 - u), min(v, 1 - v)) * 0.9
    if d < 0.004 { return Color(70, 72, 72) }
    if d < 0.016 { c = c * (d < 0.01 ? 1.06 : 0.9) }
    // 縁の折り返しの面
    // 取っ手（縦の長い溝）と鍵穴
    let hx = (u - 0.8) * 0.9, hy = (v - 0.5) * 0.9
    if abs(hx) < 0.012 && abs(hy) < 0.12 { return Color(60, 62, 64) * (0.8 + (hx + 0.012) * 18) }
    if abs(hx) < 0.02 && abs(hy) < 0.13 { c = c * 0.78 }
    let kx = (u - 0.8) * 0.9, ky = (v - 0.33) * 0.9
    if (kx * kx + ky * ky).squareRoot() < 0.012 { return Color(46, 48, 50) }
    if (kx * kx + ky * ky).squareRoot() < 0.02 { return Color(150, 152, 152) }
    return c
}

// ================= 1 面に貼る絵 =================

func glow(_ c: Color, _ x: Double, _ y: Double, _ r: Double, _ alpha: Double, _ k: CGFloat) {
    let g = NSGradient(starting: NSColor(deviceRed: c.r / 255, green: c.g / 255, blue: c.b / 255, alpha: CGFloat(alpha)), ending: NSColor(deviceRed: c.r / 255, green: c.g / 255, blue: c.b / 255, alpha: 0))!
    let p = NSPoint(x: CGFloat(x) * k, y: CGFloat(y) * k)
    g.draw(fromCenter: p, radius: 0, toCenter: p, radius: CGFloat(r) * k, options: [])
}

let dustWhite = Color(236, 236, 230)

// 館名板（館名は石の外壁に付いたステンレスの切り文字）。手本: 158（館名板はステンレスの切り文字）
func stoneAt(_ u: Double, _ v: Double, _ w: Double, _ h: Double) -> Color {
    stoneTex(frac(u * w / 3.6), frac(v * h / 3.6 + 0.05), 512)
}

sheet("hl_sign_name", 7.2, 0.8, 256, tiles: 9, back: Color(0, 0, 0), draw: { k in
    cut("汐見台ヒルズ", 0.44, 2.1, 0.42, k, font: gothic6, kern: 0.14)
    cut("SHIOMIDAI HILLS", 0.22, 5.5, 0.4, k, font: hnMedium, kern: 0.06, fit: 3.0)
}) { u, v, m in inlay(grime(stoneAt(u, v, 7.2, 0.8), u, v, 501, 0.1), m, u, v, 256, 503) }

sheet("hl_sign_lobby", 6.0, 1.0, 256, tiles: 6, back: Color(0, 0, 0), draw: { k in
    cut("SHIOMIDAI HILLS", 0.44, 3.0, 0.62, k, font: hnMedium, kern: 0.07, fit: 5.4)
    cut("オフィスロビー 2F / OFFICE LOBBY", 0.095, 3.0, 0.2, k, font: gothic6, kern: 0.025, fit: 3.4)
}) { u, v, m in inlay(grime(stoneAt(u, v, 6.0, 1.0), u, v, 511, 0.1), m, u, v, 256, 513) }

// 案内サイン。濃い灰の板に白の印刷
sheet("hl_sign_up", 2.4, 0.6, 256, tiles: 4, back: Color(54, 58, 62), draw: { k in
    let white = Color(238, 238, 234)
    R(Color(84, 88, 92), 0.02, 0.02, 2.36, 0.56, k)
    R(Color(54, 58, 62), 0.035, 0.035, 2.33, 0.53, k)
    L(white, [(0.3, 0.12), (0.3, 0.46)], 0.05, k)
    L(white, [(0.2, 0.34), (0.3, 0.46), (0.4, 0.34)], 0.05, k)
    T("2F オフィスロビー", 0.19, white, 0.62, 0.38, k, font: gothic6, anchor: 0, fit: 1.7)
    T("Office Lobby", 0.12, white, 0.62, 0.15, k, font: hnMedium, anchor: 0, kern: 0.01)
    for (x, y) in [(0.07, 0.07), (2.33, 0.07), (0.07, 0.53), (2.33, 0.53)] { D(Color(150, 152, 154), x, y, 0.012, 0.012, k) }
}) { u, v, c in grime(c, u, v, 521, 0.12) * (0.97 + hash(Int(u * 1024), Int(v * 256), 523) * 0.05) }

// フロアガイド。手本: 160（公共施設の案内サイン）。1F〜38F の表
sheet("hl_sign_floors", 1.2, 1.8, 512, back: Color(40, 42, 46), draw: { k in
    let alu = Color(168, 172, 174), silver = Color(190, 194, 196), white = Color(236, 236, 230)
    R(alu, 0, 0, 1.2, 1.8, k)
    R(Color(40, 42, 46), 0.03, 0.03, 1.14, 1.74, k)
    T("フロアガイド", 0.1, white, 0.1, 1.68, k, font: gothic8, anchor: 0, kern: 0.01)
    T("FLOOR GUIDE", 0.045, silver, 0.1, 1.57, k, font: hnMedium, anchor: 0, kern: 0.02)
    R(silver, 0.08, 1.5, 1.04, 0.004, k)
    R(Color(90, 94, 98), 0.6, 0.12, 0.003, 1.34, k)
    func use(_ f: Int) -> String {
        switch f {
        case 38, 20: return "機械室"
        case 37, 28, 14: return "会議室"
        case 25: return "港南工業"
        case 12: return "潮見商事"
        case 2: return "オフィスロビー"
        case 1: return "エントランス"
        case 3: return "テナント共用"
        default: return "オフィス"
        }
    }
    for f in 1...38 {
        let left = f >= 20
        let row = left ? 38 - f : 19 - f
        let x = left ? 0.09 : 0.65
        let y = 1.42 - Double(row) * 0.068
        T("\(f)F", 0.04, silver, x + 0.1, y, k, font: hnMedium, anchor: 1)
        T(use(f), 0.038, white, x + 0.14, y, k, font: gothic6, anchor: 0, fit: 0.36)
    }
    for (x, y) in [(0.06, 0.06), (1.14, 0.06), (0.06, 1.74), (1.14, 1.74)] { D(Color(120, 122, 124), x, y, 0.01, 0.01, k) }
}) { u, v, c in grime(c, u, v, 531, 0.12) * (1 + 0.06 * pow(max(0, sin((u + v) * 6.2832)), 8)) }

// EV ホールの階表示。ステンレスの板に黒いほうろうの字
sheet("hl_sign_floor2", 1.2, 1.2, 512, back: Color(170, 172, 174), draw: { k in
    R(Color(120, 122, 124), 0, 0, 1.2, 1.2, k)
    R(Color(176, 178, 180), 0.015, 0.015, 1.17, 1.17, k)
    T("2F", 0.82, Color(24, 24, 26), 0.6, 0.7, k, font: "DINCondensed-Bold")
    R(Color(24, 24, 26), 0.2, 0.33, 0.8, 0.006, k)
    T("オフィスロビー", 0.1, Color(24, 24, 26), 0.6, 0.23, k, font: gothic6, fit: 0.9)
    T("OFFICE LOBBY", 0.06, Color(24, 24, 26), 0.6, 0.1, k, font: hnMedium, kern: 0.02)
    for (x, y) in [(0.06, 0.06), (1.14, 0.06), (0.06, 1.14), (1.14, 1.14)] { D(Color(90, 92, 94), x, y, 0.014, 0.014, k) }
}) { u, v, c in
    var b = brushed(c, u, v, 512, 541, horizontal: true, amount: 0.04)
    if c.r < 60 { b = c }
    return grime(b, u, v, 543, 0.1)
}

// 荷さばき場の表示。濃紺地に白
sheet("hl_sign_dock", 3.0, 0.75, 256, tiles: 4, back: Color(22, 38, 84), draw: { k in
    let white = Color(240, 240, 236)
    L(white, [(0.05, 0.05), (2.95, 0.05), (2.95, 0.7), (0.05, 0.7), (0.05, 0.05)], 0.014, k)
    T("荷捌き場", 0.3, white, 0.95, 0.38, k, font: gothic8, kern: 0.04, fit: 1.5)
    R(white, 1.74, 0.14, 0.008, 0.47, k)
    T("LOADING DOCK", 0.3, white, 2.3, 0.38, k, font: "DINCondensed-Bold", kern: 0.02, fit: 1.0)
}) { u, v, c in worn(c, u, v, 551, rust: 0.12) }

// 「高さ制限 3.8m」建物の掲示板。上に黄色の帯
sheet("hl_sign_height", 0.6, 0.6, 256, back: Color(36, 60, 56), draw: { k in
    let white = Color(240, 240, 236)
    R(Color(232, 188, 34), 0, 0.5, 0.6, 0.1, k)
    R(Color(30, 30, 30), 0, 0.5, 0.6, 0.006, k)
    T("高さ制限", 0.075, Color(26, 26, 26), 0.3, 0.55, k, font: gothic8, kern: 0.01)
    T("3.8m", 0.3, white, 0.3, 0.27, k, font: "DINCondensed-Bold")
    T("HEIGHT LIMIT", 0.045, white, 0.3, 0.08, k, font: hnMedium, kern: 0.012, fit: 0.46)
    L(white, [(0.03, 0.03), (0.57, 0.03), (0.57, 0.47), (0.03, 0.47), (0.03, 0.03)], 0.007, k)
}) { u, v, c in worn(c, u, v, 561, rust: 0.12) }

// エレベーターの扉
sheet("hl_ev_door", 1.5, 2.6, 512, back: Color(150, 152, 154), draw: { k in
    R(Color(128, 130, 132), 0, 0, 1.5, 2.6, k)
    R(Color(60, 62, 64), 0.1, 0, 1.3, 2.18, k)
    G(Color(188, 190, 192), Color(166, 168, 170), 0.11, 0.02, 0.634, 2.16, 0, k)
    G(Color(166, 168, 170), Color(188, 190, 192), 0.756, 0.02, 0.634, 2.16, 0, k)
    R(Color(30, 30, 32), 0.745, 0.02, 0.01, 2.16, k)
    R(Color(70, 72, 74), 0, 0, 1.5, 0.05, k)
    // 階数表示の窓
    R(Color(176, 178, 180), 0.5, 2.27, 0.5, 0.26, k)
    R(Color(14, 16, 18), 0.55, 2.31, 0.4, 0.18, k)
    T("2", 0.15, Color(255, 138, 30), 0.78, 2.4, k, font: "DINCondensed-Bold")
    L(Color(255, 138, 30), [(0.62, 2.37), (0.66, 2.44), (0.7, 2.37)], 0.012, k)
}) { u, v, c in
    var b = brushed(c, u, v, 512, 571, horizontal: false, amount: 0.04)
    b = b * (0.97 + 0.06 * hash(Int(u * 512 / 4), 0, 573))
    // 手の高さの指紋
    let f = cloud(u, v, 20, 575, 2)
    if v > 0.45 && v < 0.6 { b = b * (1 - 0.03 * smooth(0.5, 0.8, f)) }
    return grime(b, u, v, 577, 0.1)
}

// 非常口の誘導灯。手本: 152（避難口誘導灯は緑地に白の人型）
sheet("hl_exit", 0.45, 0.15, 256, back: Color(0, 148, 84), draw: { k in
    let white = Color(244, 246, 244)
    R(Color(204, 206, 204), 0, 0, 0.45, 0.15, k)
    R(Color(0, 148, 84), 0.008, 0.008, 0.434, 0.134, k)
    // 扉
    R(white, 0.108, 0.03, 0.04, 0.09, k)
    R(Color(0, 148, 84), 0.114, 0.036, 0.028, 0.078, k)
    R(white, 0.118, 0.036, 0.02, 0.07, k)
    // 走る人
    D(white, 0.062, 0.113, 0.011, 0.011, k)
    L(white, [(0.062, 0.098), (0.07, 0.072)], 0.013, k)
    L(white, [(0.05, 0.1), (0.064, 0.09), (0.078, 0.098)], 0.011, k)
    L(white, [(0.07, 0.072), (0.056, 0.05), (0.052, 0.034)], 0.012, k)
    L(white, [(0.07, 0.072), (0.082, 0.05), (0.074, 0.034)], 0.012, k)
    R(white, 0.168, 0.02, 0.002, 0.11, k)
    T("非常口", 0.082, white, 0.3, 0.078, k, font: gothic8, kern: 0.008, fit: 0.23)
}) { u, v, c in
    let g = 1.06 - 0.2 * pow(abs(u - 0.5) * 2, 2)
    return grime(c * g, u, v, 581, 0.05)
}

// 屋内消火栓の箱の扉。手本: 155、156（赤地に白文字）
sheet("hl_hydrant", 0.75, 1.0, 512, back: Color(176, 28, 26), draw: { k in
    let white = Color(240, 238, 232)
    R(Color(210, 56, 48), 0.03, 0.03, 0.69, 0.94, k)
    R(Color(168, 24, 22), 0.045, 0.045, 0.66, 0.91, k)
    // 表示灯
    D(Color(70, 24, 22), 0.375, 0.84, 0.05, 0.05, k)
    D(Color(228, 52, 46), 0.375, 0.84, 0.038, 0.038, k)
    D(Color(255, 150, 130), 0.362, 0.853, 0.012, 0.012, k)
    T("消火栓", 0.17, white, 0.375, 0.6, k, font: gothic8, kern: 0.02, fit: 0.58)
    T("FIRE HYDRANT", 0.045, white, 0.375, 0.45, k, font: hnMedium, kern: 0.012)
    // 取っ手のくぼみと鍵
    R(Color(120, 18, 16), 0.54, 0.2, 0.1, 0.12, k)
    R(Color(196, 198, 198), 0.56, 0.22, 0.06, 0.016, k)
    D(Color(80, 82, 84), 0.6, 0.15, 0.012, 0.012, k)
    for y in [0.15, 0.5, 0.85] { R(Color(110, 14, 14), 0.035, y - 0.04, 0.012, 0.08, k) }
}) { u, v, c in worn(c, u, v, 591, rust: 0.2) }

// カウンターの前面。木の板
func counterFront(_ u: Double, _ v: Double, slats: Int, mask: Color, seed: Int) -> Color {
    var c = oak(u, v, slats, seed, gap: 0.03, size: 512)
    if v > 0.9 { c = Color(58, 44, 34) * (0.9 + hash(Int(u * 512), Int(v * 512), seed + 1) * 0.15) }
    else if v < 0.035 { c = Color(224, 218, 206) }
    return grime(c, u, v, seed + 3, 0.1)
}

sheet("hl_info", 3.0, 1.1, 512, back: Color(0, 0, 0), draw: { k in
    cut("ご案内  Information", 0.15, 1.5, 0.62, k, font: gothic6, kern: 0.015, fit: 2.4)
}) { u, v, m in inlay(counterFront(u, v, slats: 12, mask: m, seed: 601), m, u, v, 512, 605, metal: Color(206, 176, 104)) }

sheet("hl_reception", 3.0, 1.05, 512, back: Color(0, 0, 0), draw: { _ in }) { u, v, _ in
    counterFront(u, v, slats: 6, mask: Color(0, 0, 0), seed: 611)
}

// カフェの店先。ガラス越しの中
sheet("hl_shop", 3.5, 2.6, 512, back: Color(80, 54, 36), draw: { k in
    G(Color(150, 104, 66), Color(70, 46, 32), 0, 0.9, 3.5, 1.7, 90, k)
    R(Color(44, 32, 26), 0, 2.3, 3.5, 0.3, k)
    // 棚
    for x0 in [0.3, 2.4] {
        for y in [1.3, 1.72] {
            R(Color(92, 62, 42), x0, y, 0.8, 0.03, k)
            var x = x0 + 0.04
            while x < x0 + 0.74 {
                let h = 0.1 + 0.11 * hash(Int(x * 100), Int(y * 100), 621)
                let w = 0.05 + 0.03 * hash(Int(x * 100), Int(y * 100), 622)
                let tints = [Color(210, 196, 160), Color(176, 70, 52), Color(70, 110, 120), Color(226, 220, 204), Color(120, 90, 60)]
                R(tints[Int(hash(Int(x * 100), Int(y * 100), 623) * 5)], x, y + 0.03, w, h, k)
                x += w + 0.015
            }
        }
    }
    // 黒板（読めない書き込み）
    R(Color(120, 86, 56), 1.2, 1.3, 1.1, 0.92, k)
    R(Color(30, 34, 32), 1.23, 1.33, 1.04, 0.86, k)
    for row in 0..<9 {
        let y = 2.1 - Double(row) * 0.085
        var x = 1.3
        while x < 2.1 {
            let w = 0.05 + 0.18 * hash(row, Int(x * 50), 631)
            if hash(row, Int(x * 50), 632) > 0.25 {
                L(Color(168, 172, 164), [(x, y), (x + w * 0.5, y + 0.008), (x + w, y)], 0.005, k)
            }
            x += w + 0.06
        }
    }
    R(Color(168, 172, 164), 1.3, 2.15, 0.7, 0.003, k)
    // ペンダントライト
    for x in [0.6, 1.75, 2.9] {
        glow(Color(255, 214, 140), x, 2.05, 0.5, 0.55, k)
        R(Color(30, 24, 20), x - 0.004, 2.1, 0.008, 0.2, k)
        D(Color(255, 232, 170), x, 2.05, 0.09, 0.06, k)
        R(Color(36, 30, 26), x - 0.1, 2.08, 0.2, 0.025, k)
    }
    // カウンター
    R(Color(76, 54, 40), 0.15, 0, 3.2, 0.92, k)
    for i in 0..<40 { R(Color(98, 70, 50), 0.2 + Double(i) * 0.078, 0.05, 0.006, 0.82, k) }
    R(Color(222, 218, 208), 0.1, 0.92, 3.3, 0.06, k)
    // ショーケース
    R(Color(190, 210, 214), 0.3, 0.98, 1.1, 0.34, k)
    R(Color(60, 44, 34), 0.32, 1.0, 1.06, 0.03, k)
    for i in 0..<9 {
        D(Color(184, 126, 70), 0.42 + Double(i) * 0.11, 1.07, 0.04, 0.03, k)
        D(Color(214, 170, 104), 0.42 + Double(i) * 0.11, 1.2, 0.035, 0.025, k)
    }
    R(Color(150, 170, 176), 0.32, 1.145, 1.06, 0.01, k)
    // エスプレッソマシン
    R(Color(176, 178, 182), 2.0, 0.98, 0.8, 0.34, k)
    R(Color(40, 42, 46), 2.06, 1.04, 0.2, 0.22, k)
    R(Color(40, 42, 46), 2.5, 1.04, 0.2, 0.22, k)
    R(Color(210, 212, 214), 2.3, 1.2, 0.16, 0.1, k)
    for x in [2.1, 2.55, 2.9] { R(Color(238, 236, 230), x, 0.98, 0.06, 0.07, k) }
    // 窓枠
    R(Color(40, 42, 44), 0, 0, 0.05, 2.6, k)
    R(Color(40, 42, 44), 3.45, 0, 0.05, 2.6, k)
    R(Color(40, 42, 44), 0, 2.54, 3.5, 0.06, k)
}) { u, v, c in
    var g = c
    // ガラスに映る通りの空
    g = g.mix(Color(150, 176, 198), 0.28 * (1 - v) * (1 - v) + 0.04)
    g = g * (1 + 0.14 * pow(max(0, sin((u * 1 + v * 0.9) * 6.2832 * 1)), 12))
    g = g * (1 - 0.1 * smooth(0.6, 1.0, v) * 0.0)
    return grime(g, u, v, 641, 0.06)
}

// カフェの看板の帯
sheet("hl_shop_band", 3.5, 0.5, 256, tiles: 7, back: Color(24, 64, 48), draw: { k in
    let cream = Color(234, 222, 192)
    L(cream, [(0.04, 0.04), (3.46, 0.04), (3.46, 0.46), (0.04, 0.46), (0.04, 0.04)], 0.008, k)
    T("COFFEE", 0.27, cream, 1.75, 0.28, k, font: "Georgia-Bold", kern: 0.06, fit: 1.9)
    T("SHIOMIDAI", 0.06, cream, 1.75, 0.09, k, font: hnMedium, kern: 0.05)
}) { u, v, c in
    let g = noise2(u, v, 5, 80, 651)
    return grime(c * (0.94 + g * 0.12), u, v, 653, 0.14)
}

// 飲料の自販機の顔。手本: 150、151（缶・ボトル・ペットボトルの陳列）
func vending(_ name: String, _ body: Color, _ seed: Int) {
    sheet(name, 0.9, 1.83, 512, back: body, draw: { k in
        let white = Color(240, 240, 236)
        R(body * 0.78, 0, 0, 0.9, 1.83, k)
        R(body, 0.015, 0.015, 0.87, 1.8, k)
        // 上の帯
        R(white, 0.04, 1.71, 0.82, 0.09, k)
        T("COLD", 0.04, Color(30, 110, 200), 0.17, 1.755, k, font: hnBold, kern: 0.01)
        T("HOT", 0.04, Color(210, 50, 40), 0.72, 1.755, k, font: hnBold, kern: 0.01)
        R(Color(170, 172, 172), 0.04, 1.71, 0.82, 0.006, k)
        // 見本の窓
        R(Color(26, 28, 30), 0.055, 0.7, 0.79, 1.0, k)
        R(Color(10, 12, 16), 0.07, 0.72, 0.76, 0.96, k)
        let palette = [body, white, Color(222, 172, 40), Color(40, 122, 74), Color(184, 62, 44), Color(40, 40, 48), body * 1.2, Color(120, 76, 44)]
        for row in 0..<4 {
            let base = 1.5 - Double(row) * 0.24
            let pet = row < 2
            R(Color(255, 250, 236), 0.07, base + 0.168, 0.76, 0.006, k)
            R(Color(84, 86, 90), 0.07, base - 0.002, 0.76, 0.014, k)
            for i in 0..<9 {
                let x = 0.1 + Double(i) * 0.08
                let col = palette[Int(hash(row, i, seed) * 8) % 8]
                if pet {
                    let h = 0.15 - Double(row) * 0.012
                    R(col, x, base + 0.014, 0.05, h, k)
                    R(Color(236, 236, 232), x, base + 0.05, 0.05, 0.05, k)
                    R(col * 0.7, x, base + 0.065, 0.05, 0.012, k)
                    R(Color(30, 30, 34), x + 0.015, base + 0.014 + h, 0.02, 0.02, k)
                    R(Color(255, 255, 255), x + 0.006, base + 0.1, 0.005, 0.04, k)
                } else {
                    R(col, x, base + 0.014, 0.048, 0.11, k)
                    R(Color(220, 222, 224), x, base + 0.014 + 0.11, 0.048, 0.008, k)
                    R(Color(236, 236, 232), x + 0.004, base + 0.05, 0.04, 0.025, k)
                    R(Color(255, 255, 255), x + 0.006, base + 0.03, 0.004, 0.07, k)
                }
                // 値札の表示
                R(Color(8, 8, 8), x - 0.008, base - 0.04, 0.066, 0.03, k)
                T(["130", "150", "160", "120"][(i + row) % 4], 0.022, Color(220, 60, 40), x + 0.025, base - 0.0245, k, font: hnMedium)
            }
        }
        // ボタン
        for i in 0..<8 {
            let x = 0.075 + Double(i) * 0.1
            R(Color(90, 94, 98), x - 0.004, 0.56, 0.08, 0.08, k)
            R(white, x, 0.565, 0.072, 0.052, k)
            R(Color(190, 192, 192), x, 0.565, 0.072, 0.008, k)
            R(hash(i, 0, seed + 5) > 0.8 ? Color(220, 40, 30) : Color(40, 70, 40), x + 0.026, 0.625, 0.02, 0.01, k)
        }
        // 硬貨口と返却レバー、紙幣口、表示
        R(Color(60, 62, 66), 0.07, 0.34, 0.3, 0.18, k)
        R(Color(10, 10, 10), 0.14, 0.44, 0.05, 0.008, k)
        D(Color(200, 202, 204), 0.3, 0.4, 0.028, 0.028, k)
        D(Color(120, 122, 124), 0.3, 0.4, 0.016, 0.016, k)
        R(Color(60, 62, 66), 0.42, 0.34, 0.4, 0.18, k)
        R(Color(8, 8, 8), 0.46, 0.46, 0.32, 0.016, k)
        R(Color(190, 192, 192), 0.455, 0.455, 0.33, 0.003, k)
        R(Color(8, 8, 8), 0.5, 0.37, 0.12, 0.05, k)
        T("0", 0.04, Color(220, 60, 40), 0.585, 0.395, k, font: hnMedium)
        // 取り出し口
        R(Color(30, 30, 34), 0.17, 0.04, 0.56, 0.24, k)
        R(Color(10, 10, 12), 0.19, 0.06, 0.52, 0.2, k)
        R(body * 0.7, 0.19, 0.2, 0.52, 0.06, k)
        T("PUSH", 0.03, Color(214, 214, 210), 0.45, 0.225, k, font: hnMedium, kern: 0.01)
        R(Color(36, 36, 38), 0, 0, 0.9, 0.035, k)
    }) { u, v, c in
        var g = c
        // 見本の窓のガラスの映り込み
        if u > 0.07 && u < 0.93 && v > 0.07 && v < 0.62 {
            g = g * (1 + 0.1 * pow(max(0, sin((u * 1.3 + v * 0.9) * 6.2832)), 10))
            g = g.mix(Color(140, 160, 176), 0.06)
        }
        return grime(g, u, v, seed + 9, 0.12)
    }
}
vending("hl_vending_0", Color(24, 78, 156), 651)
vending("hl_vending_1", Color(192, 38, 36), 661)

// 2 t トラックの正面。ナンバーに数字は入れない
sheet("hl_truck_front", 2.4, 2.1, 512, back: Color(232, 232, 226), draw: { k in
    let white = Color(232, 232, 226)
    // 屋根の縁と車幅灯
    R(Color(212, 212, 206), 0, 1.98, 2.4, 0.12, k)
    for x in [0.25, 1.15, 2.05] { R(Color(228, 152, 34), x, 1.99, 0.1, 0.05, k) }
    // フロントガラス
    R(Color(24, 26, 28), 0.08, 1.06, 2.24, 0.92, k)
    G(Color(110, 138, 160), Color(34, 44, 54), 0.12, 1.1, 2.16, 0.84, 90, k)
    let path = NSBezierPath()
    path.move(to: NSPoint(x: 0.3 * k, y: 1.1 * k)); path.line(to: NSPoint(x: 0.9 * k, y: 1.1 * k))
    path.line(to: NSPoint(x: 1.5 * k, y: 1.94 * k)); path.line(to: NSPoint(x: 0.9 * k, y: 1.94 * k))
    NSColor(deviceRed: 1, green: 1, blue: 1, alpha: 0.1).setFill(); path.fill()
    R(Color(24, 26, 28), 1.18, 1.1, 0.04, 0.84, k)
    L(Color(20, 20, 20), [(0.3, 1.14), (1.0, 1.5)], 0.018, k)
    L(Color(20, 20, 20), [(1.3, 1.14), (2.0, 1.5)], 0.018, k)
    // 前面
    for x in [0.1, 1.78] {
        R(Color(190, 192, 194), x, 0.58, 0.52, 0.4, k)
        R(Color(250, 250, 244), x + 0.04, 0.62, 0.44, 0.32, k)
        D(Color(170, 174, 178), x + 0.26, 0.78, 0.12, 0.12, k)
        D(Color(240, 244, 240), x + 0.26, 0.78, 0.06, 0.06, k)
        R(Color(232, 150, 30), x + 0.04, 0.5, 0.3, 0.07, k)
    }
    R(Color(30, 32, 34), 0.78, 0.5, 0.84, 0.5, k)
    for i in 0..<3 {
        R(Color(176, 178, 180), 0.8, 0.54 + Double(i) * 0.15, 0.8, 0.07, k)
        R(Color(96, 98, 100), 0.8, 0.54 + Double(i) * 0.15, 0.8, 0.012, k)
    }
    D(Color(198, 200, 204), 1.2, 0.86, 0.1, 0.05, k)
    // バンパー、ナンバー
    R(Color(116, 118, 122), 0, 0.12, 2.4, 0.26, k)
    R(Color(38, 38, 42), 0, 0, 2.4, 0.12, k)
    R(Color(60, 60, 64), 0.1, 0.18, 0.3, 0.1, k)
    R(Color(60, 60, 64), 2.0, 0.18, 0.3, 0.1, k)
    R(Color(70, 72, 76), 1.0, 0.17, 0.4, 0.22, k)
    R(Color(238, 238, 232), 1.035, 0.2, 0.33, 0.165, k)
    R(Color(60, 62, 64), 1.035, 0.2, 0.33, 0.006, k)
    R(Color(60, 62, 64), 1.035, 0.359, 0.33, 0.006, k)
    D(Color(120, 122, 124), 1.07, 0.282, 0.008, 0.008, k)
    D(Color(120, 122, 124), 1.33, 0.282, 0.008, 0.008, k)
}) { u, v, c in grime(c, u, v, 671, 0.13) }

// 箱車の後ろの観音扉。手本: 148（箱車の外形）、アルミの縦の筋
sheet("hl_truck_rear", 2.8, 2.4, 512, back: Color(150, 154, 156), draw: { k in
    R(Color(138, 142, 144), 0, 0.3, 2.8, 2.1, k)
    for (x0, x1) in [(0.06, 1.395), (1.405, 2.74)] {
        G(Color(206, 210, 212), Color(190, 194, 196), x0, 0.3, x1 - x0, 2.04, 0, k)
        var x = x0 + 0.02
        while x < x1 - 0.05 {
            R(Color(166, 170, 172), x, 0.32, 0.012, 2.0, k)
            R(Color(220, 224, 226), x + 0.014, 0.32, 0.01, 2.0, k)
            x += 0.1
        }
    }
    R(Color(40, 42, 44), 1.395, 0.3, 0.01, 2.04, k)
    // 錠の棒と取っ手
    for x in [1.2, 1.6] {
        R(Color(90, 92, 94), x - 0.002, 0.42, 0.034, 1.8, k)
        R(Color(190, 194, 196), x, 0.42, 0.026, 1.8, k)
        for y in [0.45, 1.3, 2.15] { R(Color(90, 92, 94), x - 0.03, y, 0.09, 0.05, k) }
        R(Color(70, 72, 74), x - 0.045, 1.0, 0.025, 0.04, k)
        R(Color(70, 72, 74), x - 0.045, 1.4, 0.025, 0.04, k)
        R(Color(176, 180, 182), x - 0.05, 1.0, 0.012, 0.44, k)
    }
    for y in [0.5, 1.3, 2.1] {
        R(Color(80, 82, 84), 0.04, y, 0.05, 0.14, k)
        R(Color(80, 82, 84), 2.71, y, 0.05, 0.14, k)
    }
    // 枠のリベット
    for i in 0..<20 { D(Color(110, 114, 116), 0.1 + Double(i) * 0.14, 2.38, 0.006, 0.006, k) }
    // 下の反射板と尾灯
    for (x, y) in [(0.08, 0.44), (2.5, 0.44)] {
        R(Color(120, 14, 20), x, y, 0.22, 0.2, k)
        R(Color(200, 30, 40), x + 0.015, y + 0.015, 0.19, 0.17, k)
    }
    R(Color(34, 34, 38), 0, 0, 2.8, 0.2, k)
    for i in 0..<28 { R(i % 2 == 0 ? Color(206, 32, 38) : Color(236, 236, 230), 0.0 + Double(i) * 0.1, 0.2, 0.1, 0.1, k) }
    R(Color(150, 154, 156), 0, 0.3, 2.8, 0.01, k)
    R(Color(200, 30, 40), 1.3, 0.14, 0.2, 0.05, k)
}) { u, v, c in
    grime(c, u, v, 681, 0.2) * (1 - 0.06 * smooth(0.6, 0.9, noise2(u, v, 24, 3, 683)))
}

// 複合機の正面
sheet("hl_copier", 1.2, 1.2, 512, back: Color(200, 202, 200), draw: { k in
    let dark = Color(60, 62, 64)
    R(Color(176, 178, 176), 0, 0, 1.2, 1.2, k)
    G(Color(214, 216, 214), Color(194, 196, 194), 0.02, 0.1, 1.16, 1.0, 90, k)
    R(Color(236, 236, 232), 0.02, 1.05, 1.16, 0.13, k)
    R(Color(170, 172, 172), 0.02, 1.05, 1.16, 0.008, k)
    // 操作パネル
    R(Color(70, 74, 78), 0.08, 0.9, 0.66, 0.14, k)
    R(Color(18, 34, 36), 0.1, 0.92, 0.3, 0.1, k)
    for i in 0..<6 { R(Color(40, 74, 70), 0.115, 0.99 - Double(i) * 0.012, 0.15 + 0.1 * hash(i, 1, 691), 0.005, k) }
    for r in 0..<2 { for c in 0..<5 { R(Color(200, 202, 202), 0.44 + Double(c) * 0.04, 0.94 + Double(r) * 0.04, 0.03, 0.025, k) } }
    D(Color(60, 170, 90), 0.68, 0.97, 0.018, 0.018, k)
    D(Color(210, 60, 50), 0.68, 0.925, 0.012, 0.012, k)
    // 用紙トレイ 3 段
    for (i, label) in ["A4", "A3", "B4"].enumerated() {
        let y = 0.64 - Double(i) * 0.22
        R(Color(130, 132, 132), 0.06, y - 0.01, 1.08, 0.22, k)
        G(Color(224, 226, 224), Color(204, 206, 204), 0.07, y, 1.06, 0.2, 90, k)
        R(dark, 0.45, y + 0.14, 0.3, 0.03, k)
        R(Color(240, 240, 236), 0.1, y + 0.08, 0.1, 0.08, k)
        T(label, 0.04, Color(40, 40, 44), 0.15, y + 0.12, k, font: hnMedium)
    }
    R(Color(70, 72, 74), 0, 0, 1.2, 0.1, k)
    for i in 0..<6 { R(Color(150, 152, 152), 0.9 + Double(i) * 0.02, 0.84, 0.008, 0.03, k) }
}) { u, v, c in grime(c, u, v, 701, 0.12) }

// モニターの画面。暗い画面に表計算の格子がぼんやり
sheet("hl_screen", 0.56, 0.34, 256, back: Color(12, 15, 20), draw: { k in
    let line = Color(26, 34, 42)
    R(Color(20, 26, 34), 0, 0.3, 0.56, 0.04, k)
    R(Color(20, 26, 34), 0, 0, 0.04, 0.3, k)
    var x = 0.04
    while x < 0.56 { R(line, x, 0, 0.002, 0.34, k); x += 0.06 }
    var y = 0.3
    while y > 0 { R(line, 0, y, 0.56, 0.002, k); y -= 0.028 }
    for r in 0..<10 {
        for c in 0..<8 where hash(r, c, 711) > 0.45 {
            R(Color(40, 52, 62), 0.05 + Double(c) * 0.06, 0.275 - Double(r) * 0.028, 0.02 + 0.03 * hash(r, c, 712), 0.008, k)
        }
    }
    R(Color(34, 94, 64), 0.16, 0.19, 0.06, 0.028, k)
    R(Color(12, 15, 20), 0.162, 0.192, 0.056, 0.024, k)
}) { u, v, c in
    let vig = 1 - 0.5 * ((u - 0.5) * (u - 0.5) + (v - 0.5) * (v - 0.5)) * 2
    var g = c * vig
    g = g * (0.94 + hash(Int(u * 256), Int(v * 256), 713) * 0.1)
    let refl = 12 * pow(max(0, sin((u * 0.8 + v) * 6.2832)), 10)
    g = Color(g.r + refl, g.g + refl, g.b + refl)
    return g
}

// ホワイトボード。アルミ枠、薄い消し跡、マーカーの細い線
sheet("hl_whiteboard", 2.4, 1.2, 512, back: Color(236, 238, 238), draw: { k in
    R(Color(168, 172, 174), 0, 0, 2.4, 1.2, k)
    R(Color(238, 240, 240), 0.03, 0.1, 2.34, 1.07, k)
    R(Color(146, 150, 152), 0.03, 0.0, 2.34, 0.09, k)
    for (i, col) in [Color(30, 30, 34), Color(40, 70, 160), Color(190, 40, 36), Color(30, 120, 70)].enumerated() {
        R(col, 0.5 + Double(i) * 0.2, 0.03, 0.12, 0.03, k)
    }
    // 流れ図の箱と矢印、字のかわりの揺れ線
    let blue = Color(40, 72, 160), black = Color(36, 36, 42), red = Color(190, 44, 40)
    for (x, y) in [(0.3, 0.85), (1.1, 0.85), (1.9, 0.85), (1.1, 0.4)] {
        L(blue, [(x, y), (x + 0.4, y + 0.002), (x + 0.4, y + 0.24), (x, y + 0.24), (x, y)], 0.006, k)
        for r in 0..<2 { L(black, [(x + 0.05, y + 0.07 + Double(r) * 0.07), (x + 0.14, y + 0.08 + Double(r) * 0.07), (x + 0.22, y + 0.065 + Double(r) * 0.07), (x + 0.31, y + 0.075 + Double(r) * 0.07)], 0.004, k) }
    }
    L(blue, [(0.7, 0.97), (1.1, 0.97)], 0.006, k)
    L(blue, [(1.5, 0.97), (1.9, 0.97)], 0.006, k)
    L(blue, [(1.3, 0.85), (1.3, 0.64)], 0.006, k)
    L(red, [(0.4, 0.55), (0.7, 0.5), (0.9, 0.58)], 0.007, k)
    L(red, [(0.4, 0.3), (0.85, 0.3)], 0.006, k)
    for r in 0..<3 { L(black, [(1.7, 0.5 - Double(r) * 0.07), (1.82, 0.51 - Double(r) * 0.07), (1.95, 0.49 - Double(r) * 0.07), (2.1, 0.5 - Double(r) * 0.07)], 0.004, k) }
}) { u, v, c in
    var g = c
    if u > 0.012 && u < 0.988 && v > 0.07 && v < 0.91 {
        let s = noise2(u, v, 6, 3, 721)
        g = g * (1 - 0.07 * smooth(0.55, 0.85, s))
        g = g * (1 + 0.03 * sin((u * 3 + v * 2) * 6.2832))
    }
    return grime(g, u, v, 723, 0.05)
}

// 爆弾を置く所の印。ビルのゾーン表示の板
for (letter, color) in [("A", Color(196, 40, 34)), ("B", Color(30, 74, 168))] {
    sheet("hl_site_\(letter.lowercased())", 0.8, 0.8, 256, back: color, draw: { k in
        let white = Color(240, 240, 236)
        R(color * 0.7, 0, 0, 0.8, 0.8, k)
        R(color, 0.012, 0.012, 0.776, 0.776, k)
        L(white, [(0.05, 0.05), (0.75, 0.05), (0.75, 0.75), (0.05, 0.75), (0.05, 0.05)], 0.014, k)
        T("ZONE", 0.075, white, 0.4, 0.66, k, font: hnBold, kern: 0.05)
        T(letter, 0.6, white, 0.4, 0.34, k, font: hnBold)
        for (x, y) in [(0.025, 0.025), (0.775, 0.025), (0.025, 0.775), (0.775, 0.775)] { D(color * 0.5, x, y, 0.008, 0.008, k) }
    }) { u, v, c in worn(c, u, v, letter == "A" ? 731 : 732, rust: 0.2) }
}

// ---- 材質の表を出す ----
for (name, body) in materials { print("  \"\(name)\": \(body)") }
