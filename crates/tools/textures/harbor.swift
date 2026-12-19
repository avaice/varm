// HARBOR の模様（hb_*.png）を作る
//   swiftc -O crates/tools/textures/harbor.swift -o build/fps/harbor-textures && build/fps/harbor-textures crates/tools/textures
import AppKit
// 冷蔵倉庫の社章と和文は厚みのある切り文字。英字は平板に印刷。
// 色差から青い面だけを拾い、板を分割する前に下端の小口と影を焼く。
func coldLetters(_ data: UnsafeMutablePointer<UInt8>, _ width: Int, _ height: Int) {
    let row = width * 4
    // 下から処理すれば上の行は常に元の画素を参照できる。
    for y in stride(from: height - 1, through: 8, by: -1) {
        for x in 0..<width {
            let p = data + y * row + x * 4
            func blue(_ above: Int) -> Double {
                let q = p - above * row
                return min(1, max(0, (Double(q[2]) - Double(q[0]) - 20) / 84))
            }
            let paper = 1 - blue(0)
            let edge = max(blue(1), blue(2))
            let shade = (blue(3) + blue(4) + blue(5) + blue(6) + blue(7) + blue(8)) / 6
            if paper == 0 || (edge == 0 && shade == 0) { continue }
            let face = Color(Double(p[0]), Double(p[1]), Double(p[2]))
            let back = (face * (1 - 0.24 * shade)).mix(Color(20, 48, 92), edge)
            let result = edge > 0 ? Color(18, 70, 150).mix(back, paper) : back
            p[0] = UInt8(result.r)
            p[1] = UInt8(result.g)
            p[2] = UInt8(result.b)
        }
    }
}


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
    if name == "hb_cold" { coldLetters(data, wide, size) }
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

// コンテナ。色、所有者の記号、側面の社名
let containers: [(name: String, base: Color, seed: Int, code: String, brand: String, ink: Color)] = [
    ("red", Color(158, 52, 40), 1, "KRSU 418205 7", "KUROSHIO", Color(236, 232, 222)),
    ("blue", Color(44, 86, 140), 2, "SMLU 730914 9", "SHIOMI LINE", Color(236, 232, 222)),
    ("green", Color(54, 112, 84), 3, "HKYU 265580 0", "HOKUYO", Color(236, 232, 222)),
    ("orange", Color(206, 118, 44), 4, "ORCU 902647 1", "ORCA", Color(40, 40, 44)),
    ("gray", Color(168, 172, 172), 5, "SKIU 151693 5", "SEIKAI", Color(30, 52, 96)),
]

// 波板 1 枚（1.6 m 四方、縦の溝が 8 本）の色。ink は塗った字の濃さ
func corrugated(_ base: Color, _ seed: Int, _ u: Double, _ v: Double, _ ink: Color, _ amount: Double) -> Color {
    let wave = (u * 8).truncatingRemainder(dividingBy: 1)
    // 台形の山と谷。斜面の片方が明るく、もう片方が暗い
    let shade = wave < 0.12 ? 1.16 : wave < 0.5 ? 1.0 : wave < 0.62 ? 0.7 : 0.84
    let streak = cloud(u, v * 0.25, 16, seed * 31, 3)
    var c = worn(base.mix(ink, amount), u, v, seed * 7, rust: 0.45) * shade
    if streak > 0.66 {
        c = c.mix(Color(92, 56, 38), (streak - 0.66) * 1.6)
    }
    return c
}

for c in containers {
    texture("hb_cont_\(c.name)", 256) { u, v, _ in corrugated(c.base, c.seed, u, v, c.ink, 0) }

    // 側面の社名。2.4 × 0.8 m の板で、波板の 1.6 m の周期にそろえて貼ると下の模様とつながる
    texture("hb_logo_\(c.name)", 256, tiles: 3, draw: { s in
        text(c.brand, s * 0.78, Color(255, 255, 255), s * 0.5, s * 0.47, aspect: 3, font: "Futura-Bold", kern: s * 0.02, fit: s * 0.86)
    }) { u, v, mask in
        corrugated(c.base, c.seed, (u * 1.5).truncatingRemainder(dividingBy: 1), v * 0.5, c.ink, mask.r / 255 * 0.92)
    }

    // 扉。2.34 × 2.5 m
    texture("hb_cdoor_\(c.name)", 512, draw: { s in
        let dark = c.base * 0.55, light = c.base * 1.12
        fill(c.base, 0, 0, s, s)
        // 浅い横の段
        for i in 0..<5 {
            let y = s * (0.1 + 0.17 * CGFloat(i))
            fill(light, s * 0.03, y, s * 0.94, s * 0.012)
            fill(dark, s * 0.03, y - s * 0.012, s * 0.94, s * 0.012)
        }
        fill(dark, s * 0.497, 0, s * 0.006, s) // 合わせ目
        fill(Color(30, 30, 30), 0, 0, s * 0.012, s)
        fill(Color(30, 30, 30), s * 0.988, 0, s * 0.012, s)
        // 錠の棒と、受け金、取っ手
        for x in [0.13, 0.37, 0.63, 0.87] {
            fill(Color(64, 66, 68), s * (x - 0.004), 0, s * 0.03, s)
            fill(Color(188, 190, 188), s * (x - 0.012), 0, s * 0.024, s)
            for y in [0.03, 0.3, 0.68, 0.95] {
                fill(Color(120, 122, 122), s * (x - 0.03), s * y - 5, s * 0.06, 10)
            }
            let side: CGFloat = x < 0.5 ? 1 : -1
            fill(Color(170, 172, 170), s * x, s * 0.43, side * s * 0.1, s * 0.014)
            fill(Color(110, 112, 112), s * x + side * s * 0.085, s * 0.42, s * 0.02, s * 0.034)
        }
        for y in [0.08, 0.36, 0.64, 0.92] { // ちょうつがい
            fill(Color(120, 122, 122), s * 0.012, s * y - 7, s * 0.04, 14)
            fill(Color(120, 122, 122), s * 0.948, s * y - 7, s * 0.04, 14)
        }
        // 右の扉: 実物と同じく錠の棒を避け、記号は鋼板だけに吹く。
        let code = c.code.split(separator: " ").map(String.init)
        text(code[0], s * 0.052, c.ink, s * 0.662, s * 0.895, font: helvetica, anchor: 0, fit: s * 0.177)
        text(code[1], s * 0.052, c.ink, s * 0.662, s * 0.840, font: helvetica, anchor: 0, fit: s * 0.136)
        text(code[2], s * 0.046, c.ink, s * 0.824, s * 0.839, font: helvetica, fit: s * 0.026)
        let x0 = s * 0.807, x1 = s * 0.844, y0 = s * 0.815, y1 = s * 0.866
        stroke(c.ink, [(x0, y0), (x0, y1), (x1, y1), (x1, y0), (x0, y0)], s * 0.0026)
        text("22G1", s * 0.046, c.ink, s * 0.662, s * 0.775, font: helvetica, anchor: 0, fit: s * 0.178)
        let rows = [("MAX. GROSS", "30,480 KG", "67,200 LB"), ("TARE", "2,200 KG", "4,850 LB"), ("NET", "28,280 KG", "62,350 LB"), ("CU. CAP.", "33.2 CU.M", "1,172 CU.FT")]
        for (i, row) in rows.enumerated() {
            let y = s * (0.717 - 0.0703 * CGFloat(i))
            text(row.0, s * 0.022, c.ink, s * 0.662, y, font: helvetica, anchor: 0, fit: s * 0.105)
            text(row.1, s * 0.022, c.ink, s * 0.844, y - s * 0.0215, font: helvetica, anchor: 1, fit: s * 0.163)
            text(row.2, s * 0.022, c.ink, s * 0.844, y - s * 0.043, font: helvetica, anchor: 1, fit: s * 0.163)
        }
        // 左の扉: 扉の鋼板に収まる小さな社名、点検の銘板、高さの注意。
        text(c.brand, s * 0.039, c.ink, s * 0.244, s * 0.862, font: "Futura-Bold", fit: s * 0.18)
        fill(Color(176, 178, 174), s * 0.17, s * 0.17, s * 0.16, s * 0.1)
        for i in 0..<5 {
            fill(Color(90, 92, 92), s * 0.18, s * (0.185 + 0.016 * CGFloat(i)), s * (i % 2 == 0 ? 0.14 : 0.1), 2)
        }
        fill(Color(232, 190, 34), s * 0.66, s * 0.2, s * 0.2, s * 0.07)
        fill(Color(26, 26, 26), s * 0.66, s * 0.2, s * 0.2, 3)
        fill(Color(26, 26, 26), s * 0.66, s * 0.27 - 3, s * 0.2, 3)
        text("CAUTION  8'6\" HIGH", s * 0.026, Color(26, 26, 26), s * 0.76, s * 0.236, font: helvetica)
    }) { u, v, color in worn(color, u, v, c.seed * 13, rust: 0.5) }
}

// 赤れんが。24 × 7.5 cm、目地 1 cm。1 枚は 2.4 m
texture("hb_brick", 512) { u, v, _ in
    let rows = 28.0
    let row = floor(v * rows)
    let shift = Int(row) % 2 == 0 ? 0.0 : 0.5
    let x = u * 10 + shift
    let (bx, by) = (x - floor(x), v * rows - row)
    let grime = cloud(u, v, 5, 77)
    if bx < 0.045 || by < 0.13 {
        return Color(150, 144, 132) * (0.75 + grime * 0.35)
    }
    let id = hash(Int(floor(x)) % 10, Int(row), 9)
    let base = Color(142, 66, 46).mix(Color(104, 48, 38), id).mix(Color(170, 96, 60), hash(Int(floor(x)) % 10, Int(row), 11) * 0.5)
    let grain = cloud(u, v, 64, 3, 2)
    return base * (0.72 + grain * 0.3 + grime * 0.22) * (by < 0.2 || bx < 0.07 ? 0.82 : 1)
}

// 海。1 枚は 8 m
texture("hb_water", 256) { u, v, _ in
    let wave = cloud(u, v * 2, 6, 21) * 0.6 + cloud(u + 0.3, v * 3, 14, 5, 2) * 0.4
    return Color(24, 62, 78).mix(Color(70, 120, 132), wave * wave * 1.4)
}

// ブルーシート。1 枚は 2 m
texture("hb_tarp", 256) { u, v, _ in
    let fold = cloud(u, v, 5, 41)
    let weave = (Int(u * 128) + Int(v * 128)) % 2 == 0 ? 1.0 : 0.94
    return Color(30, 92, 196) * (0.6 + fold * 0.7) * weave
}

// 黄と黒のしま。1 枚は 0.8 m
texture("hb_hazard", 128) { u, v, _ in
    let stripe = ((u + v) * 4).truncatingRemainder(dividingBy: 1) < 0.5
    return worn(stripe ? Color(232, 186, 30) : Color(34, 34, 36), u, v, 13, rust: 0.3)
}

// 町の建物の壁。1 枚は 6 m × 6 m で 2 階分、窓が 2 列
texture("hb_windows", 512, draw: { s in
    fill(Color(196, 188, 170), 0, 0, s, s)
    fill(Color(150, 142, 128), 0, 0, s, s * 0.07) // 1 階の腰
    fill(Color(170, 162, 146), 0, s * 0.49, s, s * 0.025) // 階の境
    for floor in 0..<2 {
        for column in 0..<2 {
            let x = s * (0.12 + 0.5 * CGFloat(column)), y = s * (0.17 + 0.5 * CGFloat(floor))
            fill(Color(112, 116, 118), x - 5, y - 5, s * 0.26 + 10, s * 0.2 + 10) // 枠
            fill(Color(52, 70, 84), x, y, s * 0.26, s * 0.2)
            fill(Color(84, 108, 122), x, y + s * 0.11, s * 0.26, s * 0.09) // 映った空
            fill(Color(112, 116, 118), x + s * 0.13 - 2, y, 4, s * 0.2)
            fill(Color(140, 134, 122), x - 9, y - 12, s * 0.26 + 18, 7) // 窓台
        }
    }
}) { u, v, c in
    let stain = cloud(u, v, 4, 55)
    let drip = cloud(u, v * 0.2, 24, 8, 2)
    return c * (0.8 + stain * 0.26) * (drip > 0.7 ? 0.9 : 1)
}

// 鉄の扉
texture("hb_door", 256, draw: { s in
    fill(Color(86, 92, 96), 0, 0, s, s)
    fill(Color(70, 104, 110), s * 0.05, s * 0.02, s * 0.9, s * 0.95)
    fill(Color(58, 90, 96), s * 0.12, s * 0.56, s * 0.76, s * 0.34)
    fill(Color(58, 90, 96), s * 0.12, s * 0.08, s * 0.76, s * 0.4)
    fill(Color(196, 196, 190), s * 0.78, s * 0.47, s * 0.1, s * 0.035) // 取っ手
    fill(Color(40, 40, 40), s * 0.81, s * 0.42, s * 0.04, s * 0.03) // 鍵穴
    fill(Color(236, 234, 226), s * 0.3, s * 0.74, s * 0.4, s * 0.1) // 札
    text("STAFF ONLY", s * 0.075, Color(170, 30, 26), s * 0.5, s * 0.79, aspect: 0.48, font: helvetica, fit: s * 0.36)
}) { u, v, c in worn(c, u, v, 61, rust: 0.4) }

// 発泡スチロールの魚箱。無地で、PP バンドが 2 本かかり、荷札が貼ってある
func foam(_ u: Double, _ v: Double, _ c: Color, _ seed: Int) -> Color {
    let beads = cloud(u, v, 96, seed, 2)
    let dirt = cloud(u, v, 5, seed + 3)
    return c * (0.9 + beads * 0.07 + dirt * 0.07)
}

func tag(_ s: CGFloat, _ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) {
    fill(Color(248, 246, 236), x, y, w, h)
    fill(Color(196, 40, 34), x, y + h * 0.78, w, h * 0.22)
    for i in 0..<3 {
        fill(Color(70, 70, 76), x + w * 0.08, y + h * (0.12 + 0.2 * CGFloat(i)), w * (i == 1 ? 0.55 : 0.8), max(2, h * 0.07))
    }
    ring(Color(196, 40, 34), x + w * 0.8, y + h * 0.3, h * 0.2, h * 0.2 * w / h * 0.6, 2)
}

// 横。上の 2 割がふた
texture("hb_fish", 256, draw: { s in
    fill(Color(236, 238, 236), 0, 0, s, s)
    fill(Color(224, 227, 226), s * 0.06, s * 0.1, s * 0.88, s * 0.56) // 浅くへこんだ面
    fill(Color(240, 242, 240), s * 0.06, s * 0.1, s * 0.88, s * 0.02)
    fill(Color(206, 210, 210), s * 0.06, s * 0.64, s * 0.88, s * 0.02)
    for x in [0.34, 0.66] {
        fill(Color(238, 240, 238), s * (x - 0.02), s * 0.1, s * 0.04, s * 0.56) // 補強の筋
    }
    fill(Color(170, 176, 178), 0, s * 0.775, s, s * 0.018) // ふたの合わせ目の影
    fill(Color(244, 246, 244), 0, s * 0.793, s, s * 0.012)
    for x in [0.2, 0.8] { // バンド
        fill(Color(40, 96, 170), s * (x - 0.014), 0, s * 0.028, s)
        fill(Color(90, 140, 200), s * (x - 0.014), 0, s * 0.006, s)
    }
    tag(s, s * 0.4, s * 0.3, s * 0.2, s * 0.24)
}) { u, v, c in foam(u, v, c, 19) }

// ふた
texture("hb_fish_lid", 256, draw: { s in
    fill(Color(238, 240, 238), 0, 0, s, s)
    fill(Color(226, 229, 228), s * 0.07, s * 0.07, s * 0.86, s * 0.86)
    fill(Color(206, 210, 210), s * 0.07, s * 0.07, s * 0.86, s * 0.012)
    fill(Color(206, 210, 210), s * 0.07, s * 0.07, s * 0.012, s * 0.86)
    for x in [0.2, 0.8] {
        fill(Color(40, 96, 170), s * (x - 0.014), 0, s * 0.028, s)
        fill(Color(90, 140, 200), s * (x - 0.014), 0, s * 0.006, s)
    }
    tag(s, s * 0.36, s * 0.52, s * 0.3, s * 0.24)
    fill(Color(170, 196, 220), s * 0.32, s * 0.2, s * 0.2, s * 0.12) // 保冷の札
    text("要冷蔵", s * 0.09, Color(20, 60, 140), s * 0.42, s * 0.26, aspect: 1.5, font: gothic)
}) { u, v, c in foam(u, v, c, 23) }

// 樹脂の魚かご。格子の筋と、持ち手の穴
for (name, base) in [("blue", Color(36, 96, 176)), ("yellow", Color(222, 170, 40))] {
    texture("hb_tote_\(name)", 256, draw: { s in
        let dark = base * 0.62, light = base * 1.18
        fill(base, 0, 0, s, s)
        fill(light, 0, s * 0.86, s, s * 0.14) // ふち
        fill(dark, 0, s * 0.84, s, s * 0.025)
        for i in 0..<7 {
            let x = s * (0.04 + 0.153 * CGFloat(i))
            fill(dark, x, s * 0.06, s * 0.012, s * 0.78)
            fill(light, x + s * 0.012, s * 0.06, s * 0.012, s * 0.78)
        }
        for y in [0.06, 0.3, 0.56] {
            fill(dark, 0, s * y, s, s * 0.016)
            fill(light, 0, s * y + s * 0.016, s, s * 0.012)
        }
        fill(Color(18, 22, 30), s * 0.36, s * 0.66, s * 0.28, s * 0.1) // 持ち手
        fill(light, s * 0.36, s * 0.76, s * 0.28, s * 0.014)
        text("SHIOMI GYOKYO", s * 0.07, light * 1.2, s * 0.5, s * 0.44, font: helvetica)
    }) { u, v, c in worn(c, u, v, 37, rust: 0.12) }
}

// 設置場所の印。壁に吹き付けた型抜きの字
for (letter, color) in [("A", Color(200, 52, 36)), ("B", Color(36, 84, 176))] {
    texture("hb_site_\(letter.lowercased())", 256, draw: { s in
        fill(Color(228, 224, 210), 0, 0, s, s)
        ring(color, s * 0.5, s * 0.5, s * 0.4, s * 0.4, s * 0.07)
        text(letter, s * 0.58, color, s * 0.5, s * 0.5, font: "Helvetica-Bold")
    }) { u, v, c in worn(c, u, v, letter == "A" ? 71 : 72, rust: 0.25) }
}

// 構内の案内板。青地に白。面は 2:1
for (letter, place) in [("A", "CONTAINER YARD"), ("B", "COLD STORAGE")] {
    for (way, left) in [("l", true), ("r", false)] {
        texture("hb_to_\(letter.lowercased())\(way)", 256, tiles: 2, draw: { s in
            let white = Color(240, 240, 236)
            fill(Color(20, 78, 150), 0, 0, s, s)
            stroke(white, [(s * 0.03, s * 0.06), (s * 0.97, s * 0.06), (s * 0.97, s * 0.94), (s * 0.03, s * 0.94), (s * 0.03, s * 0.06)], s * 0.025)
            // 矢印
            let (tip, end): (CGFloat, CGFloat) = left ? (0.1, 0.36) : (0.9, 0.64)
            let head: CGFloat = left ? 0.08 : -0.08
            stroke(white, [(s * end, s * 0.6), (s * tip, s * 0.6)], s * 0.09)
            stroke(white, [(s * (tip + head), s * 0.82), (s * tip, s * 0.6), (s * (tip + head), s * 0.38)], s * 0.09)
            let at = left ? s * 0.68 : s * 0.32
            text(letter, s * 0.6, white, at, s * 0.58, aspect: 2, font: "Helvetica-Bold")
            text(place, s * 0.15, white, s * 0.5, s * 0.17, aspect: 2, font: helvetica, fit: s * 0.84)
        }) { u, v, c in worn(c, u, v, 81, rust: 0.2) }
    }
}

// 関係者以外立入禁止。白地に、赤い丸と斜線、黒い人。面は 2:3 の縦長
texture("hb_keepout", 512, draw: { s in
    let red = Color(206, 30, 36), black = Color(24, 24, 24)
    let a: CGFloat = 2.0 / 3.0
    fill(Color(244, 244, 240), 0, 0, s, s)
    stroke(red, [(s * 0.03, s * 0.02), (s * 0.97, s * 0.02), (s * 0.97, s * 0.98), (s * 0.03, s * 0.98), (s * 0.03, s * 0.02)], s * 0.02)
    let (cx, cy, ry) = (s * 0.5, s * 0.69, s * 0.23)
    let rx = ry / a
    // 人
    disc(black, cx, cy + ry * 0.55, rx * 0.15, ry * 0.15)
    fill(black, cx - rx * 0.2, cy - ry * 0.12, rx * 0.4, ry * 0.5)
    fill(black, cx - rx * 0.34, cy - ry * 0.1, rx * 0.1, ry * 0.46)
    fill(black, cx + rx * 0.24, cy - ry * 0.1, rx * 0.1, ry * 0.46)
    fill(black, cx - rx * 0.2, cy - ry * 0.68, rx * 0.17, ry * 0.58)
    fill(black, cx + rx * 0.03, cy - ry * 0.68, rx * 0.17, ry * 0.58)
    ring(red, cx, cy, rx, ry, s * 0.045)
    stroke(red, [(cx - rx * 0.7, cy + ry * 0.7), (cx + rx * 0.7, cy - ry * 0.7)], s * 0.04)
    text("関係者以外", s * 0.115, black, s * 0.5, s * 0.375, aspect: a, font: gothic, fit: s * 0.8)
    text("立入禁止", s * 0.17, red, s * 0.5, s * 0.23, aspect: a, font: "HiraginoSans-W8", fit: s * 0.84)
    text("AUTHORIZED PERSONNEL ONLY", s * 0.062, black, s * 0.5, s * 0.085, aspect: a, font: helvetica, fit: s * 0.84)
}) { u, v, c in worn(c, u, v, 94, rust: 0.18) }

// 安全第一。緑の十字。面は 4:1
texture("hb_safety", 256, tiles: 4, draw: { s in
    let green = Color(22, 132, 72)
    fill(Color(244, 244, 238), 0, 0, s, s)
    text("安全", s * 0.62, green, s * 0.22, s * 0.48, aspect: 4, font: "HiraginoSans-W8")
    text("第一", s * 0.62, green, s * 0.78, s * 0.48, aspect: 4, font: "HiraginoSans-W8")
    fill(green, s * 0.47, s * 0.14, s * 0.06, s * 0.72)
    fill(green, s * 0.41, s * 0.38, s * 0.18, s * 0.24)
}) { u, v, c in worn(c, u, v, 97, rust: 0.25) }

// 消火器。面は 1:2 の縦長
texture("hb_fire", 256, draw: { s in
    fill(Color(204, 34, 30), 0, 0, s, s)
    for (i, ch) in ["消", "火", "器"].enumerated() {
        text(ch, s * 0.28, Color(248, 246, 240), s * 0.5, s * (0.8 - 0.3 * CGFloat(i)), aspect: 0.5, font: "HiraginoSans-W8")
    }
}) { u, v, c in worn(c, u, v, 98, rust: 0.15) }

// 横長の看板。draw は横 aspect、縦 1 の座標で描く
func board(_ name: String, _ aspect: CGFloat, _ back: Color, seed: Int, rust: Double = 0.25, draw: @escaping (CGFloat, CGFloat) -> Void) {
    texture(name, 256, tiles: Int(aspect), draw: { s in
        fill(back, 0, 0, s, s)
        draw(s, aspect)
    }) { u, v, c in worn(c, u, v, seed, rust: rust) }
}

// 冷凍倉庫。社章と英字、下に社名
board("hb_cold", 4, Color(238, 238, 232), seed: 92) { s, a in
    let blue = Color(18, 70, 150)
    // 社章: 丸に波 3 本
    let (cx, cy, ry) = (s * 0.1, s * 0.5, s * 0.36)
    disc(blue, cx, cy, ry / a, ry)
    for i in 0..<3 {
        let y = cy + ry * (0.38 - 0.38 * CGFloat(i))
        stroke(Color(238, 238, 232), [(cx - ry / a * 0.6, y), (cx - ry / a * 0.2, y + ry * 0.14), (cx + ry / a * 0.2, y - ry * 0.14), (cx + ry / a * 0.6, y)], s * 0.035)
    }
    text("潮見冷蔵", s * 0.6, blue, s * 0.59, s * 0.58, aspect: a, font: "HiraginoSans-W8", kern: s * 0.06, fit: s * 0.74)
    text("SHIOMI COLD STORAGE CO., LTD.", s * 0.17, Color(40, 44, 52), s * 0.59, s * 0.15, aspect: a, font: helvetica, kern: s * 0.02, fit: s * 0.74)
}

// 倉庫の番号
texture("hb_no3", 256, draw: { s in
    fill(Color(238, 238, 232), 0, 0, s, s)
    text("3", s * 0.92, Color(18, 70, 150), s * 0.5, s * 0.5, font: condensed)
}) { u, v, c in worn(c, u, v, 99, rust: 0.3) }

// 魚市場。白い板に筆の字、屋号の丸印
board("hb_market", 4, Color(240, 236, 224), seed: 93) { s, a in
    let red = Color(186, 36, 30), black = Color(26, 24, 24)
    ring(red, s * 0.09, s * 0.5, s * 0.3 / a, s * 0.3, s * 0.04)
    text("潮", s * 0.4, red, s * 0.09, s * 0.52, aspect: a, font: "HiraMinProN-W6")
    text("潮見魚市場", s * 0.62, black, s * 0.52, s * 0.56, aspect: a, font: "HiraMinProN-W6", kern: s * 0.03, fit: s * 0.62)
    text("SHIOMI FISH MARKET", s * 0.15, black, s * 0.52, s * 0.14, aspect: a, font: helvetica, kern: s * 0.02)
    text("卸売", s * 0.26, red, s * 0.93, s * 0.5, aspect: a, font: "HiraMinProN-W6", fit: s * 0.1)
}

// 港の名前。港湾の案内板の形
board("hb_name", 4, Color(16, 92, 84), seed: 91) { s, a in
    let white = Color(240, 240, 234)
    stroke(white, [(s * 0.012, s * 0.05), (s * 0.988, s * 0.05), (s * 0.988, s * 0.95), (s * 0.012, s * 0.95), (s * 0.012, s * 0.05)], s * 0.02)
    text("潮見埠頭", s * 0.5, white, s * 0.34, s * 0.58, aspect: a, font: gothic, kern: s * 0.02)
    text("Shiomi Wharf", s * 0.19, white, s * 0.34, s * 0.17, aspect: a, font: "HelveticaNeue-Medium")
    fill(white, s * 0.655, s * 0.14, s * 0.004, s * 0.72)
    text("BERTH", s * 0.2, white, s * 0.83, s * 0.76, aspect: a, font: helvetica, kern: s * 0.02)
    text("3 – 4", s * 0.52, white, s * 0.83, s * 0.4, aspect: a, font: condensed)
}

// コンテナヤード
board("hb_yard", 4, Color(232, 228, 214), seed: 95) { s, a in
    let red = Color(176, 44, 30)
    fill(red, 0, 0, s, s * 0.1)
    fill(red, 0, s * 0.9, s, s * 0.1)
    text("CY-1", s * 0.62, red, s * 0.17, s * 0.5, aspect: a, font: condensed)
    text("CONTAINER YARD", s * 0.5, Color(36, 36, 40), s * 0.63, s * 0.58, aspect: a, font: condensed, kern: s * 0.012, fit: s * 0.62)
    text("SPEED LIMIT 15 km/h", s * 0.17, Color(36, 36, 40), s * 0.63, s * 0.2, aspect: a, font: helvetica, kern: s * 0.02)
}

// 船名
board("hb_ship", 5, Color(34, 44, 66), seed: 96, rust: 0.2) { s, a in
    text("第八潮見丸", s * 0.66, Color(232, 230, 220), s * 0.5, s * 0.5, aspect: a, font: gothic, kern: s * 0.05)
}

// 無地
texture("hb_yellow", 16) { _, _, _ in Color(226, 180, 36) }
texture("hb_navy", 16) { _, _, _ in Color(34, 44, 66) }
texture("hb_hull", 16) { _, _, _ in Color(124, 42, 34) }
