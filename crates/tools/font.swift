// 画面に出す字だけの、小さなフォントを作る
//   font <TTF> <出力.ttf> <使う字の入ったファイル...>
// 太さを 700 に決めて、字の形を書き直す。crates/font が読む表だけを入れる
import CoreGraphics
import CoreText
import Foundation

let args = CommandLine.arguments
var letters = Set<UInt32>(0x20...0x7E)
for path in args[3...] {
    let text = try! String(contentsOfFile: path, encoding: .utf8)
    // 注釈は画面に出ない
    for line in text.split(separator: "\n") {
        let code = line.range(of: "//").map { line[..<$0.lowerBound] } ?? line
        code.unicodeScalars.filter { $0.value > 0x7E }.forEach { letters.insert($0.value) }
    }
}
let codes = letters.sorted()
let descriptor = (CTFontManagerCreateFontDescriptorsFromURL(URL(fileURLWithPath: args[1]) as CFURL) as! [CTFontDescriptor])[0]
let bold = CTFontDescriptorCreateCopyWithVariation(descriptor, 0x7767_6874 as NSNumber, 700)
// 1 単位を 1 にして、フォントの単位のまま読む
let units = CTFontGetUnitsPerEm(CTFontCreateWithFontDescriptor(bold, 16, nil))
let font = CTFontCreateWithFontDescriptor(bold, CGFloat(units), nil)

extension Data {
    mutating func put<T: FixedWidthInteger>(_ values: T...) {
        for value in values { Swift.withUnsafeBytes(of: value.bigEndian) { append(contentsOf: $0) } }
    }
    mutating func align() { while count % 4 != 0 { append(0) } }
}

struct Glyph {
    var contours: [[(x: Int, y: Int, on: Bool)]] = []
    var advance = 0
}

func read(_ glyph: CGGlyph) -> Glyph {
    var glyph = glyph, result = Glyph(), size = CGSize.zero
    CTFontGetAdvancesForGlyphs(font, .horizontal, &glyph, &size, 1)
    result.advance = Int(size.width.rounded())
    CTFontCreatePathForGlyph(font, glyph, nil)?.applyWithBlock { element in
        let points = element.pointee.points
        func add(_ i: Int, _ on: Bool) {
            result.contours[result.contours.count - 1].append((Int(points[i].x.rounded()), Int(points[i].y.rounded()), on))
        }
        switch element.pointee.type {
        case .moveToPoint: result.contours.append([]); add(0, true)
        case .addLineToPoint: add(0, true)
        case .addQuadCurveToPoint: add(0, false); add(1, true)
        case .closeSubpath: break
        default: fatalError("3 次の曲線は書けません")
        }
    }
    // 始めの点に戻ってきた点は、重ねて書かない
    for i in result.contours.indices {
        let contour = result.contours[i]
        if contour.count > 1, let last = contour.last, last.on, last.x == contour[0].x, last.y == contour[0].y { result.contours[i].removeLast() }
    }
    result.contours.removeAll { $0.count < 3 }
    return result
}

var glyphs = [Glyph(advance: Int(units))] + codes.map { code in
    var char = UniChar(code), glyph = CGGlyph(0)
    guard CTFontGetGlyphsForCharacters(font, &char, &glyph, 1) else { fatalError("no glyph: \(code)") }
    return read(glyph)
}
// 数字は、どれも同じ幅で並べる
let digits = codes.indices.filter { (0x30...0x39).contains(codes[$0]) }.map { $0 + 1 }
let digit = digits.map { glyphs[$0].advance }.max()!
for i in digits {
    let shift = (digit - glyphs[i].advance) / 2
    glyphs[i].advance = digit
    glyphs[i].contours = glyphs[i].contours.map { $0.map { ($0.x + shift, $0.y, $0.on) } }
}

var glyf = Data(), loca = Data(), hmtx = Data()
for glyph in glyphs {
    loca.put(UInt32(glyf.count))
    let points = glyph.contours.flatMap { $0 }
    let (xs, ys) = (points.map { $0.x }, points.map { $0.y })
    hmtx.put(UInt16(glyph.advance), UInt16(bitPattern: Int16(xs.min() ?? 0)))
    if points.isEmpty { continue }
    glyf.put(Int16(glyph.contours.count), Int16(xs.min()!), Int16(ys.min()!), Int16(xs.max()!), Int16(ys.max()!))
    var end = -1
    for contour in glyph.contours {
        end += contour.count
        glyf.put(UInt16(end))
    }
    glyf.put(UInt16(0)) // 命令なし
    // 1 バイトで書ける差は短く書く
    var (flags, x, y, before) = (Data(), Data(), Data(), (0, 0))
    for point in points {
        func delta(_ value: Int, _ short: UInt8, _ same: UInt8, _ out: inout Data) -> UInt8 {
            if value == 0 { return same }
            if abs(value) < 256 {
                out.put(UInt8(abs(value)))
                return short | (value > 0 ? same : 0)
            }
            out.put(Int16(value))
            return 0
        }
        flags.put((point.on ? 1 : 0) | delta(point.x - before.0, 2, 16, &x) | delta(point.y - before.1, 4, 32, &y))
        before = (point.x, point.y)
    }
    glyf.append(flags)
    glyf.append(x)
    glyf.append(y)
    glyf.align()
}
loca.put(UInt32(glyf.count))

let (ascent, descent) = (Int16(CTFontGetAscent(font).rounded()), Int16(-CTFontGetDescent(font).rounded()))
var head = Data(), hhea = Data(), maxp = Data(), cmap = Data(), os2 = Data()
head.put(UInt32(0x0001_0000), UInt32(0x0001_0000), UInt32(0), UInt32(0x5F0F_3CF5))
head.put(UInt16(0), UInt16(units))
head.append(Data(count: 16)) // 日付
head.put(Int16(0), Int16(0), Int16(0), Int16(0), Int16(1), Int16(8), Int16(2), Int16(1), Int16(0)) // 太字、loca は 4 バイト
hhea.put(UInt32(0x0001_0000))
hhea.put(ascent, descent, Int16(0))
hhea.append(Data(count: 24))
hhea.put(UInt16(glyphs.count))
maxp.put(UInt32(0x0001_0000))
maxp.put(UInt16(glyphs.count))
maxp.append(Data(count: 26))
cmap.put(UInt16(0), UInt16(1), UInt16(3), UInt16(10))
cmap.put(UInt32(12))
cmap.put(UInt16(12), UInt16(0))
cmap.put(UInt32(16 + codes.count * 12), UInt32(0), UInt32(codes.count))
for (i, code) in codes.enumerated() { cmap.put(code, code, UInt32(i + 1)) }
os2.put(UInt16(0), UInt16(0), UInt16(700), UInt16(5))
os2.append(Data(count: 54))
os2.put(UInt16(0x20)) // 62: 太字
os2.put(UInt16(codes[0]), UInt16(codes.last!))
os2.put(ascent, descent, Int16(0))
os2.put(UInt16(ascent), UInt16(-descent))

let tables = [("OS/2", os2), ("cmap", cmap), ("glyf", glyf), ("head", head), ("hhea", hhea), ("hmtx", hmtx), ("loca", loca), ("maxp", maxp)]
var file = Data(), body = Data()
file.put(UInt32(0x0001_0000))
file.put(UInt16(tables.count), UInt16(128), UInt16(3), UInt16(0))
for (name, table) in tables {
    var padded = table
    padded.align()
    let sum = stride(from: 0, to: padded.count, by: 4).reduce(UInt32(0)) { sum, i in
        padded[i..<i + 4].reduce(UInt32(0)) { $0 << 8 | UInt32($1) } &+ sum
    }
    file.append(name.data(using: .ascii)!)
    file.put(sum, UInt32(12 + tables.count * 16 + body.count), UInt32(table.count))
    body.append(padded)
}
file.append(body)
try! file.write(to: URL(fileURLWithPath: args[2]))
print("\(args[2]): \(codes.count) 字, \(file.count / 1024) KB")
